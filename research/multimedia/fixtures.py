"""Generate clear, silent-except-for-test-pulses MP4 files. Requires FFmpeg with libx264."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile


def digest(path):
    h = hashlib.sha256()
    with path.open('rb') as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b''):
            h.update(chunk)
    return h.hexdigest()


def encode(*args):
    subprocess.run(['ffmpeg', '-v', 'error', '-nostdin', '-n', *args], check=True)


def build(out, seconds):
    out.mkdir(parents=True, exist_ok=False)
    files = {}
    for width, height in [(854, 480), (1280, 720)]:
        path = out / f'{height}.mp4'
        with tempfile.TemporaryDirectory(dir=out) as tmp:
            # Encode the moving pattern once, then remux loops without decoder resets.
            loop = Path(tmp) / 'loop.mp4'
            pattern = f'testsrc2=size={width}x{height}:rate=30:duration=8'
            flash = "drawbox=x=0:y=0:w=100:h=100:color=white:t=fill:enable='lt(mod(t,2),0.2)'"
            encode('-f', 'lavfi', '-i', pattern, '-vf', flash, '-an', '-c:v', 'libx264',
                   '-threads', '1', '-preset', 'veryfast', '-crf', '25', '-g', '60',
                   '-bf', '0', '-profile:v', 'high', '-level:v', '3.1', '-pix_fmt', 'yuv420p', loop)
            encode('-stream_loop', '-1', '-i', loop, '-f', 'lavfi', '-i',
                   'sine=frequency=440:sample_rate=48000', '-af',
                   "volume='if(lt(mod(t,2),0.2),0.2,0)':eval=frame",
                   '-t', str(seconds), '-c:v', 'copy', '-c:a', 'aac', '-profile:a', 'aac_low',
                   '-b:a', '96k', '-ac', '2', '-movflags', '+faststart', path)
        streams = json.loads(subprocess.check_output([
            'ffprobe', '-v', 'error', '-show_entries',
            'stream=codec_name,profile,width,height,level,pix_fmt,r_frame_rate,nb_frames,duration,sample_rate,channels',
            '-of', 'json', path]))['streams']
        v, a = streams
        if not (v['codec_name'] == 'h264' and v['profile'] == 'High' and v['level'] == 31
                and (v['width'], v['height']) == (width, height) and v['pix_fmt'] == 'yuv420p'
                and v['r_frame_rate'] == '30/1' and int(v['nb_frames']) == seconds * 30
                and a['codec_name'] == 'aac' and a['profile'] == 'LC' and a['channels'] == 2
                and a['sample_rate'] == '48000'
                and all(abs(float(s['duration']) - seconds) < 0.045 for s in streams)):
            raise ValueError(streams)
        files[path.name] = {'sha256': digest(path), 'bytes': path.stat().st_size, 'streams': streams}
    manifest = {'seconds': seconds, 'files': files, 'ffmpeg':
                subprocess.check_output(['ffmpeg', '-version'], text=True).splitlines()[0]}
    data = json.dumps(manifest, indent=2)
    (out / 'manifest.json').write_text(data + '\n')
    print(data)


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('out', type=Path)
    parser.add_argument('--seconds', type=int, choices=[8, 600], default=600)
    args = parser.parse_args()
    build(args.out, args.seconds)
