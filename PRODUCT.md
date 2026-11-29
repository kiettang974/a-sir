# ASR Studio Product Context

## Product
ASR Studio transcribes Vietnamese audio locally on macOS and Windows. Whisper uses Metal on macOS and Vulkan on Windows when available. A-Sir uses Claude, ChatGPT or Gemini when the user requests AI cleanup, meeting minutes or a diagram. These requests can include transcript text and glossary entries. Cleanup includes saved meeting notes and attachments when present. Meeting minutes include that context when selected and may include template columns. If automatic fallback is enabled, the app can retry with another configured provider.

## Primary User & Usage Scene
- **User:** Vietnamese business analyst, project manager, or team lead reviewing recorded Vietnamese/bilingual meetings (30–120 minutes) at a desktop workstation during daytime or office lighting.
- **Core Jobs:**
  1. Queue audio files or recordings from Voice Memos on macOS and transcribe on-device with resumable checkpoints.
  2. Read, verify, and clean transcripts (applying custom domain glossary terms).
  3. Generate, edit, verify (via click-to-seek timestamp audio playback), and export meeting minutes to Email HTML, Excel (`.xlsx`), or Word (`.docx`) using built-in or custom templates.

## Surface Mode
- **Primary mode:** `Operate` + `Read`.
- The interface stays calm and recedes behind the transcript and meeting-note document. Generous whitespace, clear action hierarchy (one primary action per toolbar, secondary actions tucked into a compact `⋯` overflow menu), and trustworthy native-feeling states outweigh decorative novelty.
