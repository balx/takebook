"""Several takes of a voice line, each scored by speech recognition, and the best one kept.
take add --score records how well Whisper heard the script; take pick --best picks the highest score.
Needs take, faster-whisper (pip install faster-whisper) and a TTS command; the default is macOS `say`.
  python3 examples/voice_scores.py "The father saw him from far away and ran to him." --takes 4
  python3 examples/voice_scores.py "..." --tts 'my-tts --text {text} --seed {seed} --out {out}'
"""
import argparse, difflib, json, os, re, shlex, subprocess

from faster_whisper import WhisperModel

ap = argparse.ArgumentParser()
ap.add_argument('text')
ap.add_argument('--shot', default='line01')
ap.add_argument('--takes', type=int, default=3)
ap.add_argument('--tts', default='say -r {rate} -o {out} --data-format=LEI16@24000 {text}',
                help='command with {text}, {out} and optionally {seed} / {rate}')
a = ap.parse_args()

if not os.path.isdir('.takes'):
    subprocess.run(['take', 'init'], check=True)
model = WhisperModel('base.en' if a.tts.startswith('say') else 'large-v3', device='cpu', compute_type='int8')
words = lambda s: re.sub(r'[^\w ]', ' ', s.lower()).split()
out = a.shot + '.wav'

for k in range(a.takes):
    seed, rate = 100 + k, 150 + 25 * k   # say has no seed: vary its speed instead
    cmd = [part.format(text=a.text, out=out, seed=seed, rate=rate) for part in shlex.split(a.tts)]
    subprocess.run(cmd, check=True)
    heard = ' '.join(s.text.strip() for s in model.transcribe(out, beam_size=5)[0])
    score = round(difflib.SequenceMatcher(None, words(a.text), words(heard)).ratio(), 3)
    gen = {'text': a.text, 'heard': heard, 'seed': seed, 'cmd': cmd}
    subprocess.run(['take', 'add', '--shot', a.shot, out, '--score', str(score), '--gen', json.dumps(gen)], check=True)

subprocess.run(['take', 'pick', '--best', a.shot], check=True)
subprocess.run(['take', 'ls', '--shot', a.shot], check=True)
subprocess.run(['take', 'export', 'selects'], check=True)   # selects/<shot>.wav is the best take
