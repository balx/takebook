# Examples

| File | Shows | Needs |
| :--- | :--- | :--- |
| [ffmpeg.sh](ffmpeg.sh) | the whole loop: three takes of a clip, reject, pick, export; runs anywhere (CI runs it) | take, ffmpeg |
| [stills.sh](stills.sh) | five seeds of a still from an image model; seed and prompt read from the command | take, [mflux](https://github.com/filipstrand/mflux) |
| [voice_scores.py](voice_scores.py) | voice takes scored by speech recognition, `take pick --best` keeps the best | take, faster-whisper, macOS `say` or any TTS |
