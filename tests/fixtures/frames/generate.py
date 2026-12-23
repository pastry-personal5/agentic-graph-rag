#!/usr/bin/env python3
"""Regenerate the synthetic video sampling fixtures in this folder with FFmpeg.

Each second of `opening.mp4` has its own background color and a white box, so
a sampled frame's window and content are known.
"""
import os
import subprocess

os.chdir(os.path.dirname(os.path.abspath(__file__)))
COLORS = "red green blue yellow magenta cyan orange purple white gray".split()
SIZE = "160x120"


def ffmpeg(*args):
    subprocess.run(["ffmpeg", "-v", "error", "-y", *args], check=True)


def segments(colors, rate=10, extra=""):
    """One second per color at `rate`, each with a white box at its own place."""
    inputs, filters = [], []
    for n, color in enumerate(colors):
        inputs += ["-f", "lavfi", "-i", f"color=c={color}:s={SIZE}:r={rate}:d=1"]
        box = "" if color == "black" else f",drawbox=x={10 + n * 12}:y=30:w=40:h=40:color=white:t=fill"
        filters.append(f"[{n}:v]null{box}[v{n}]")
    chain = "".join(f"[v{n}]" for n in range(len(colors)))
    graph = ";".join(filters) + f";{chain}concat=n={len(colors)}:v=1:a=0{extra},format=yuv420p[out]"
    return inputs + ["-filter_complex", graph, "-map", "[out]"]


ENCODE = ["-c:v", "libx264", "-preset", "veryslow", "-crf", "30", "-g", "300", "-bf", "2"]

# Eight distinct windows followed by footage after the eighth.
ffmpeg(*segments(COLORS), *ENCODE, "opening.mp4")
# A short clip of two and a half seconds.
ffmpeg(*segments(COLORS[:3]), *ENCODE, "-t", "2.5", "short.mp4")
# One frame every two seconds.
ffmpeg(*segments(COLORS, extra=",fps=0.5"), *ENCODE, "lowrate.mp4")
# Variable frame times 0, 0.35, 0.8, 1.35, 2.0, 2.75, 3.6, 4.55, 5.6, 6.75, 8.0.
ffmpeg(*segments(COLORS, extra=",select='lt(n,11)',setpts='(N*N*0.05+N*0.3)/TB'"), *ENCODE,
       "-fps_mode", "vfr", "variable.mp4")
# The track starts 1.5 seconds into the movie through an edit list.
ffmpeg("-itsoffset", "1.5", "-i", "opening.mp4", "-c", "copy", "delayed.mov")
# Stored landscape and shown turned a quarter.
ffmpeg("-display_rotation", "90", "-i", "short.mp4", "-c", "copy", "rotated.mov")
# A dark scene with low-contrast detail.
ffmpeg("-f", "lavfi", "-i", f"color=c=0x101010:s={SIZE}:r=10:d=2,drawbox=x=40:y=30:w=60:h=50:color=0x2a2a2a:t=fill",
       "-c:v", "libx264", "-crf", "18", "-pix_fmt", "yuv420p", "dark.mp4")
# Two and a half black seconds, then content.
ffmpeg(*segments(["black", "black", "black", "red", "green"], extra=",trim=start=0.5,setpts=PTS-STARTPTS"), *ENCODE,
       "blank-start.mp4")
ffmpeg("-f", "lavfi", "-i", f"color=c=black:s={SIZE}:r=10:d=3", "-c:v", "libx264", "-pix_fmt", "yuv420p", "blank.mp4")

# Large source frames exercise both persisted preparation recipes and rotation.
ffmpeg("-f", "lavfi", "-i", "color=c=red:s=2880x1440:r=2:d=2,drawbox=x=500:y=300:w=700:h=400:color=white:t=fill",
       "-c:v", "libx264", "-preset", "ultrafast", "-crf", "30", "-pix_fmt", "yuv420p", "wide.mp4")
ffmpeg("-display_rotation", "90", "-i", "wide.mp4", "-c", "copy", "wide-rotated.mov")
