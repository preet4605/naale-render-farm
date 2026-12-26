# Offline pilot dialogue

| Line ID | Actor | Original pilot text | Built-in voice | PCM samples at 48 kHz (mono) |
| --- | --- | --- | --- | ---: |
| kept_it | Giver | I kept it for you. | Flite US English RMS | 82,800 |
| lock_up | Receiver | Thank you. I'll lock up. | Flite US English SLT | 96,480 |

Both files contain actual synthetic speech from the locally installed Carnegie
Mellon Flite voice libraries, not output from a speech service or an impersonation
prompt. No voice model, person's recording, or Flite library is bundled. The
runtime reads the embedded, original voiced lines; it never runs Flite, FFmpeg,
Python, or a network process.

alignment.json records the half-open phoneme ranges from the *same source
utterance* as the sound. The authoring program traverses Flite's Segment relation
and fetches its native 16 kHz WAV before discarding the utterance. It rounds each
model boundary to a source sample, then maps it to 48 kHz exactly ×3. The final
pause is bounded to the actual waveform length (Flite renders in vocoder
frames); first and internal pauses are retained. The measured relation values
are saved alongside the sample ranges. They're synthesized alignment data, not
independently transcribed human timing.

The bundled files and their alignment are the exact reproducible runtime input.
This release does not include a speech synthesizer or accept arbitrary narration.
Creating new voices would be a separate authoring step with new native integration
and independent timing review. No optional authoring tool is needed to build, edit,
or render the included scene.
