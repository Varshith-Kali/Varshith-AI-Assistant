#[cfg_attr(target_os = "macos", allow(dead_code))]
const CREDENTIAL_PREFIX: &str = "OpenCluely:BYOK:";
#[cfg(target_os = "macos")]
const KEYCHAIN_SERVICE: &str = "OpenCluely:BYOK";

#[cfg_attr(target_os = "macos", allow(dead_code))]
fn target_name(provider: &str) -> String {
    format!(
        "{CREDENTIAL_PREFIX}{}",
        provider.trim().to_ascii_lowercase()
    )
}

#[cfg(target_os = "windows")]
mod imp {
    use super::target_name;
    use std::slice;
    use windows::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree,
        CredReadW, CredWriteW,
    };
    use windows::core::{HSTRING, PWSTR};

    pub fn store_api_key(provider: &str, secret: &str) -> Result<(), String> {
        let trimmed = secret.trim();
        if trimmed.is_empty() {
            return delete_api_key(provider);
        }

        let target = HSTRING::from(target_name(provider));
        let mut secret_bytes = trimmed.as_bytes().to_vec();
        let user = HSTRING::from("opencluely-local-user");

        let cred = CREDENTIALW {
            Flags: Default::default(),
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(target.as_ptr().cast_mut()),
            Comment: PWSTR::null(),
            LastWritten: Default::default(),
            CredentialBlobSize: secret_bytes.len() as u32,
            CredentialBlob: secret_bytes.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: std::ptr::null_mut(),
            TargetAlias: PWSTR::null(),
            UserName: PWSTR(user.as_ptr().cast_mut()),
        };

        unsafe { CredWriteW(&cred, 0) }
            .map_err(|e| format!("CredWriteW failed for provider `{provider}`: {e}"))
    }

    pub fn load_api_key(provider: &str) -> Option<String> {
        let target = HSTRING::from(target_name(provider));
        let mut cred_ptr: *mut CREDENTIALW = std::ptr::null_mut();

        let ok = unsafe { CredReadW(&target, CRED_TYPE_GENERIC, None, &mut cred_ptr) };
        if ok.is_err() || cred_ptr.is_null() {
            return None;
        }

        let extracted = unsafe {
            let cred = &*cred_ptr;
            if cred.CredentialBlob.is_null() || cred.CredentialBlobSize == 0 {
                None
            } else {
                let bytes =
                    slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize);
                String::from_utf8(bytes.to_vec()).ok()
            }
        };
        unsafe {
            CredFree(cred_ptr.cast());
        }
        extracted.filter(|s| !s.is_empty())
    }

    pub fn delete_api_key(provider: &str) -> Result<(), String> {
        let target = HSTRING::from(target_name(provider));
        let _ = unsafe { CredDeleteW(&target, CRED_TYPE_GENERIC, None) };
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::KEYCHAIN_SERVICE;
    use security_framework::passwords::{
        delete_generic_password, get_generic_password, set_generic_password,
    };

    fn account_name(provider: &str) -> String {
        provider.trim().to_ascii_lowercase()
    }

    pub fn store_api_key(provider: &str, secret: &str) -> Result<(), String> {
        let trimmed = secret.trim();
        if trimmed.is_empty() {
            return delete_api_key(provider);
        }
        let account = account_name(provider);
        set_generic_password(KEYCHAIN_SERVICE, &account, trimmed.as_bytes())
            .map_err(|e| format!("macOS Keychain save failed for `{provider}`: {e}"))
    }

    pub fn load_api_key(provider: &str) -> Option<String> {
        let account = account_name(provider);
        let bytes = get_generic_password(KEYCHAIN_SERVICE, &account).ok()?;
        String::from_utf8(bytes).ok().filter(|s| !s.is_empty())
    }

    pub fn delete_api_key(provider: &str) -> Result<(), String> {
        let account = account_name(provider);
        let _ = delete_generic_password(KEYCHAIN_SERVICE, &account);
        Ok(())
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod imp {
    use super::target_name;

    pub fn store_api_key(provider: &str, _secret: &str) -> Result<(), String> {
        Err(format!(
            "Secure credential storage unavailable for `{}` on this OS",
            target_name(provider)
        ))
    }

    pub fn load_api_key(_provider: &str) -> Option<String> {
        None
    }

    pub fn delete_api_key(_provider: &str) -> Result<(), String> {
        Ok(())
    }
}

/// Maps a provider id used by OpenCluely to its standard environment variable name.
fn env_var_for_provider(provider: &str) -> Option<&'static str> {
    match provider.trim().to_ascii_lowercase().as_str() {
        "gemini" => Some("GEMINI_API_KEY"),
        "groq" => Some("GROQ_API_KEY"),
        "openrouter" => Some("OPENROUTER_API_KEY"),
        "openai" => Some("OPENAI_API_KEY"),
        "anthropic" => Some("ANTHROPIC_API_KEY"),
        "deepgram" => Some("DEEPGRAM_API_KEY"),
        "azure_speech" => Some("AZURE_SPEECH_KEY"),
        "azure_region" => Some("AZURE_SPEECH_REGION"),
        _ => None,
    }
}

/// Parses a single key from `.env`-formatted text (ignores comments, blanks, and wrapping quotes).
#[cfg(any(debug_assertions, test))]
pub fn parse_dotenv_value(content: &str, key: &str) -> Option<String> {
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        if k.trim() != key {
            continue;
        }
        let val = v.trim();
        let unquoted = val
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .or_else(|| val.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
            .unwrap_or(val)
            .trim();
        if !unquoted.is_empty() {
            return Some(unquoted.to_string());
        }
    }
    None
}

/// Reads a provider key from process env vars or a local `.env` file as a fallback when no
/// OS-encrypted credential is stored yet.
fn load_env_or_dotenv_key(provider: &str) -> Option<String> {
    let var_name = env_var_for_provider(provider)?;
    if let Ok(val) = std::env::var(var_name) {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    #[cfg(debug_assertions)]
    let mut candidates = vec![std::path::PathBuf::from(".env")];
    #[cfg(debug_assertions)]
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join(".env"));
    }
    #[cfg(debug_assertions)]
    for path in candidates {
        if let Ok(content) = std::fs::read_to_string(path)
            && let Some(val) = parse_dotenv_value(&content, var_name)
        {
            return Some(val);
        }
    }
    None
}

/// Persists a provider API key in OS-native encrypted storage (Windows Credential Manager / macOS Keychain).
pub fn store_api_key(provider: &str, secret: &str) -> Result<(), String> {
    imp::store_api_key(provider, secret)
}

/// Retrieves a provider API key from OS-native encrypted storage, falling back to environment
/// variables or a local gitignored `.env` file for development convenience.
pub fn load_api_key(provider: &str) -> Option<String> {
    imp::load_api_key(provider).or_else(|| load_env_or_dotenv_key(provider))
}

/// Removes a stored provider API key from OS-native encrypted storage.
pub fn delete_api_key(provider: &str) -> Result<(), String> {
    imp::delete_api_key(provider)
}

/// Redacts common API key prefixes, header secrets, and query-param tokens before logging.
pub fn redact_sensitive_tokens(text: &str) -> String {
    text.split_whitespace()
        .map(|token| {
            let lower = token.to_ascii_lowercase();
            if token.starts_with("AIza")
                || token.starts_with("sk-")
                || token.starts_with("gsk_")
                || lower.starts_with("bearer=")
                || lower.starts_with("x-goog-api-key=")
                || lower.starts_with("x-api-key=")
                || lower.starts_with("api_key=")
                || lower.contains("key=aiza")
            {
                "[REDACTED]".to_string()
            } else {
                token.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redact_sensitive_tokens_masks_provider_secrets() {
        let line = "Authorization failed key sk-1234567890 AIzaSyTest123 bearer=abc";
        let redacted = redact_sensitive_tokens(line);
        assert!(!redacted.contains("sk-1234567890"));
        assert!(!redacted.contains("AIzaSyTest123"));
        assert!(!redacted.contains("bearer=abc"));
        assert!(redacted.contains("[REDACTED]"));
    }

    #[test]
    fn target_name_normalizes_provider_case() {
        assert_eq!(target_name("  Gemini "), "OpenCluely:BYOK:gemini");
    }

    #[test]
    fn parse_dotenv_value_handles_comments_quotes_and_blanks() {
        let env = "\
            # comment\n\
            GEMINI_API_KEY=\n\
            GROQ_API_KEY=\"gsk_example_123\"\n\
            OPENAI_API_KEY='sk-test-456'\n\
            OTHER=abc\n";
        assert_eq!(parse_dotenv_value(env, "GEMINI_API_KEY"), None);
        assert_eq!(
            parse_dotenv_value(env, "GROQ_API_KEY").as_deref(),
            Some("gsk_example_123")
        );
        assert_eq!(
            parse_dotenv_value(env, "OPENAI_API_KEY").as_deref(),
            Some("sk-test-456")
        );
    }
}
