# ASR Studio Product Context

## Product
ASR Studio transcribes Vietnamese audio locally on macOS and Windows. Whisper uses Metal on macOS and Vulkan on Windows when available. A-Sir uses Claude, ChatGPT or Gemini when the user requests AI cleanup, meeting minutes or a diagram. These requests can include transcript text and glossary entries. Cleanup includes saved meeting notes and attachments when present. Meeting minutes include that context when selected and may include template columns. If automatic fallback is enabled, the app can retry with another configured provider.

## Users and recording scenarios

ASR Studio serves people who need to capture Vietnamese or bilingual speech and return to the parts that matter. It covers students and teachers reviewing lessons, workshop participants and facilitators, interviewers, people recording personal notes, and teams documenting meetings. Recordings range from a short voice memo to a full class, workshop, or meeting. The app must accommodate both in-room and online audio sources.

| Scenario | What the user needs from the recording |
| --- | --- |
| Lesson or lecture | Find a topic, replay an explanation, and review key concepts, examples, and open questions. |
| Workshop or training | Revisit instructions, exercises, demonstrations, and group discussion in the order they happened. |
| Interview | Review questions and answers by speaker and find quotable passages. |
| Personal voice note | Capture a thought quickly and turn it into readable notes or a short checklist. |
| Meeting | Verify decisions, owners, due dates, and unresolved questions, then export reviewed minutes. |

## Core jobs

1. Record or import audio, transcribe it locally with resumable processing for long files, and keep the recording available for review.
2. Find and replay relevant passages using timestamps. Verify, clean, and correct transcripts without losing the original wording or audio reference.
3. Choose an output that fits the recording. Use study notes for a lesson, a recap for a workshop, a Q&A outline for an interview, a short note or checklist for personal capture, and structured minutes for a meeting. Keep the choice changeable without re-transcribing audio.
4. Edit and export the reviewed result. Meeting minutes continue to support clipboard HTML for email and Excel or Word templates.

## Surface Mode
- **Primary mode:** `Operate` + `Read`.
- Keep the recording, transcript, playback, and search easy to reach across scenarios. Show output-specific controls when the user chooses what to create.
- Use one primary action per toolbar and place secondary actions in the `⋯` menu.
