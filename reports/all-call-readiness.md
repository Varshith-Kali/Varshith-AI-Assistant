# All-call readiness and scenario matrix

Automatic mode uses lightweight request cues. It provides guidance for meetings, interviews, technical and coding requests, presentations, learning, business discussions and brainstorming. Ambiguous questions follow general guidance. Explicit skills override the automatic response guidance. A live caption by itself does not dispatch an answer. Auto-Watch is a separate opt-in screen workflow.

**Preconditions** for native scenarios are a disposable OpenCluely configuration, a successful platform build and test fixtures containing no private content. Provider scenarios also require a working key for a free-tier eligible route. Hardware and remote prerequisites are given below. Direct API observations and frontend component checks are distinguished from desktop results.

| # | Scenario and controlled steps | Expected | Actual and result | Issue |
|---|---|---|---|---|
| 1 | Create a chat from Answer Deck. | Empty chat and selected ID survive reopening. | Frontend controls exercised. Native state blocked. | OC-01, OC-09 |
| 2 | Reopen a seeded chat and ask a follow-up about a saved fact. | Uses the same chat's completed turns. | Frontend state exercised. Native replay blocked. | OC-07, OC-09 |
| 3 | Ask for one word in a new chat. | Stream visible text and save the completed turn. | Gemini direct stream succeeded 5/5. Desktop blocked. | OC-09 |
| 4 | Ask for trade-offs in a supplied architecture. | Choose an enabled reasoning-capable route and explain trade-offs. | Routing logic inspected. Native/provider reasoning run pending. | OC-06, OC-09 |
| 5 | Submit two prompts quickly with different markers. | Unique IDs and answers in submission order. | Frontend tests covered missed initialization and late events. Simultaneous native requests blocked. | OC-01, OC-05 |
| 6 | Open a dummy slide and take a screen snapshot. | Correct monitor and directed answer. | Native capture blocked. | OC-09, OC-10 |
| 7 | Select a region with a large printed phrase. | Local OCR extracts phrase and takes the text route. | Native OCR blocked. | OC-09, OC-10 |
| 8 | Ask about the dominant color of a fixture image. | Vision route produces requested color. | Gemini direct image stream matched 3/3. App screenshot path blocked. | OC-09 |
| 9 | Record a short non-sensitive test sentence and submit its caption. | Final caption stays in its recording's chat, followed by the requested answer. | Direct Gemini Live matched a synthetic spoken fixture. Native recording, caption assignment and follow-up blocked. | OC-09, OC-10, OC-12 |
| 10 | Submit a caption, then attach or capture its related slide in the same chat. | Answer can reference both completed turns. | Native path blocked. Single-request audio/screen composition is pending. | OC-07, OC-12 |
| 11 | Load a long synthetic chat and repeat an early question. | Recent completed turns fit the replay budget. | Native long-session memory and replay tests blocked. | OC-07, OC-11 |
| 12 | Switch chats and delete an originating chat while its capture is running. | Active selection stays stable and deleted chat stays deleted. | Frontend stale-event test passed. Native test blocked. | OC-01, OC-05 |
| 13 | Disable a configured route and select a working enabled route. | Disabled provider receives no prompts. | Frontend readiness test passed. Gemini list returned 200, Groq list returned 403. | OC-06, OC-13 |
| 14 | Use a controlled local test endpoint that delays its response. | Timeout and eligible fallback resolve the request. | No real desktop test. | OC-05, OC-06, OC-09 |
| 15 | Disconnect test network during a request. | Helpful error and consistent local history. | No real desktop test. | OC-02, OC-09 |
| 16 | Introduce a controlled HTTP 429 via a test endpoint without exhausting production quota. | Cooldown prevents retries and fallback remains bounded. | No real desktop test. | OC-06, OC-09 |
| 17 | Launch, save a disposable chat, exit and launch again. | Chat and settings reload without ghost requests. | Dev and production launch blocked by MSVC. | OC-02, OC-09 |
| 18 | Update a setting, restart and verify the saved value. | Effective setting and UI agree. | UI save patterns exercised. Native restart blocked. | OC-02, OC-09 |
| 19 | Add two notes with distinct tags. Ask about one, then delete it and repeat. | Relevant excerpt only, with deletion reflected in later lookups. | UI CRUD tested. Native retrieval blocked. | OC-03 |
| 20 | Save a response style, ask a generic question, then try an interview prompt. | Style applies consistently and unrelated profile details stay out. | Profile UI and save failure tested. Native prompt composition blocked. | OC-04, OC-07 |
| 21 | Stop a streaming answer, then start another. | Stop resolves the loading state. Late chunks don't attach to a different response. | Native stop and timing blocked. | OC-05 |
| 22 | Run a 60-minute controlled call with intermittent questions. | Stable UI and bounded CPU/RAM throughout. | No native desktop sample. | OC-11, OC-12 |
| 23 | Repeat capture with mixed-DPI monitors and one negative monitor origin. | Correct monitor, scale and region each time. | Historical inventory has one monitor. | OC-10 |
| 24 | Share a controlled browser and desktop meeting to a second device with known marker windows. | Both participants can verify which surfaces were shared. | A native build and second participant were unavailable. | OC-10, OC-14 |
| 25 | Disconnect and reconnect a microphone or speaker during a controlled session. | The affected source reports failure. Remaining sources keep running and a fresh capture recovers. | Native and physical device test pending. | OC-10, OC-12 |

## Content coverage after launch becomes available

Use a synthetic meeting with named owners, an architecture comparison, a job interview with a fictional candidate supplied as fixture data, customer planning, a beginner lesson, a test slide, a coding error, idea generation and an ambiguous discussion. Check that the app distinguishes background remarks, requests and questions, and that a manual skill override changes the format. Content-quality evaluation in actual calls remains pending.
