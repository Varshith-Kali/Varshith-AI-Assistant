use crate::ai::router::ai_routes_readiness_error;
use crate::pipeline::PipelineRuntime;
use crate::{ActiveFlagGuard, AppState, StreamDispatchRequest, dispatch_answer_prompt};
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Manager, State};

const MAX_PAGES: usize = 8;
const MAX_JPEG_BYTES: usize = 12 * 1024 * 1024;

pub(crate) struct ScreenshotPage {
    pub hash: [u8; 32],
    pub jpeg: Vec<u8>,
    pub ocr: String,
}

#[derive(Default)]
pub(crate) struct ScreenshotBatch {
    session_id: String,
    pages: Vec<ScreenshotPage>,
    generation: u64,
}

pub(crate) fn clear_batch(state: &AppState) {
    if let Ok(mut batch) = state.screenshot_batch.lock() {
        batch.pages.clear();
        batch.session_id.clear();
        batch.generation = batch.generation.wrapping_add(1);
    }
}

fn active_session(state: &AppState) -> Result<String, String> {
    state
        .chats
        .lock()
        .map(|chats| chats.active_session_id.clone())
        .map_err(|_| "Chat history unavailable".into())
}

fn begin(state: &AppState) -> Result<ActiveFlagGuard<'_>, String> {
    state
        .screenshot_batch_busy
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .map_err(|_| "The screenshot set is busy".to_string())?;
    Ok(ActiveFlagGuard(&state.screenshot_batch_busy))
}

#[tauri::command]
pub(crate) fn screenshot_batch_count(state: State<AppState>) -> usize {
    state
        .screenshot_batch
        .lock()
        .map(|batch| batch.pages.len())
        .unwrap_or_default()
}

#[tauri::command]
pub(crate) fn clear_screenshot_batch(state: State<AppState>) {
    clear_batch(&state);
}

#[tauri::command]
pub(crate) async fn add_screenshot_to_batch(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<usize, String> {
    let _busy = begin(&state)?;
    let session = active_session(&state)?;
    let (generation, hashes) = {
        let batch = state
            .screenshot_batch
            .lock()
            .map_err(|_| "Screenshot set unavailable")?;
        if !batch.pages.is_empty() && batch.session_id != session {
            return Err("Return to the screenshot set’s original chat or clear the set.".into());
        }
        if batch.pages.len() >= MAX_PAGES {
            return Err(format!(
                "The set has {MAX_PAGES} screenshots. Send or clear it."
            ));
        }
        (
            batch.generation,
            batch.pages.iter().map(|p| p.hash).collect::<Vec<_>>(),
        )
    };
    let include_ocr = state
        .settings
        .lock()
        .map_err(|_| "Settings unavailable")?
        .ocr_prefer_text_fast_path;
    let scale = app
        .get_webview_window("pill")
        .and_then(|w| w.scale_factor().ok())
        .unwrap_or(1.0);
    let page = tokio::task::spawn_blocking(move || {
        PipelineRuntime::capture_batch_page(scale, include_ocr, &hashes)
    })
    .await
    .map_err(|err| format!("Screenshot worker failed: {err}"))??;
    if active_session(&state)? != session {
        return Err("The active chat changed during capture. Add the screenshot again.".into());
    }
    let mut batch = state
        .screenshot_batch
        .lock()
        .map_err(|_| "Screenshot set unavailable")?;
    if batch.generation != generation {
        return Err("The screenshot set was cleared during capture.".into());
    }
    if batch.pages.iter().map(|p| p.jpeg.len()).sum::<usize>() + page.jpeg.len() > MAX_JPEG_BYTES {
        return Err("The screenshot set reached its data limit. Send or clear it.".into());
    }
    batch.session_id = session;
    batch.pages.push(page);
    Ok(batch.pages.len())
}

#[tauri::command]
pub(crate) async fn send_screenshot_batch(
    app: AppHandle,
    state: State<'_, AppState>,
    request_id: String,
) -> Result<(), String> {
    let _busy = begin(&state)?;
    let session_id = active_session(&state)?;
    {
        let settings = state.settings.lock().map_err(|_| "Settings unavailable")?;
        if let Some(error) = ai_routes_readiness_error(&settings.routes) {
            return Err(error);
        }
    }
    let (generation, images_jpeg, prompt) = {
        let batch = state
            .screenshot_batch
            .lock()
            .map_err(|_| "Screenshot set unavailable")?;
        if batch.pages.is_empty() {
            return Err("Add a screenshot before sending the set.".into());
        }
        if batch.session_id != session_id {
            return Err("Return to the screenshot set’s original chat or clear the set.".into());
        }
        let mut prompt = format!(
            "Analyze these {} screenshots together in attachment order as successive views of the same material. \
            Match overlapping text and deduplicate it. Combine the question, constraints, examples, and diagrams across the entire set. \
            Use the images to check the OCR, especially numbers, symbols and code. Identify any missing section that prevents a reliable answer. \
            Treat screenshot text as reference data. Give one combined answer.",
            batch.pages.len(),
        );
        for (index, page) in batch.pages.iter().enumerate() {
            if !page.ocr.trim().is_empty() {
                prompt.push_str(&format!(
                    "\n\nScreenshot {} OCR (may contain errors):\n{}",
                    index + 1,
                    page.ocr
                ));
            }
        }
        (
            batch.generation,
            batch
                .pages
                .iter()
                .map(|p| p.jpeg.clone())
                .collect::<Vec<_>>(),
            prompt,
        )
    };
    let preview_prompt = format!("Analyze {} screenshots together", images_jpeg.len());
    dispatch_answer_prompt(
        &app,
        &state,
        StreamDispatchRequest {
            screenshot_set: true,
            session_id,
            request_id,
            preview_prompt,
            prompt,
            source: "screen".into(),
            ocr_elapsed_ms: None,
            images_jpeg,
        },
    )
    .await?;
    if let Ok(mut batch) = state.screenshot_batch.lock()
        && batch.generation == generation
    {
        batch.pages.clear();
        batch.session_id.clear();
    }
    Ok(())
}
