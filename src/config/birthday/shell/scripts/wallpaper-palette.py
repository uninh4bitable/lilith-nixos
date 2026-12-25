"""Record the shell palette after a wallpaper switch or session restore."""
import colorsys
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def analyse(image):
    """(crimson, colourfulness): red-dominated art, and the mean saturation of the lit pixels
    (0 grey .. ~0.6 vivid), which lets the raster palette go neutral on a grey wallpaper."""
    pixels = subprocess.check_output([
        "ffmpeg", "-nostdin", "-loglevel", "error", "-i", str(image),
        "-vf", "scale=64:64:flags=area", "-frames:v", "1",
        "-pix_fmt", "rgb24", "-f", "rawvideo", "pipe:1",
    ], timeout=12)
    red = chromatic = lit = 0
    saturation_sum = 0.0
    for r, g, b in zip(pixels[::3], pixels[1::3], pixels[2::3]):
        hue, saturation, value = colorsys.rgb_to_hsv(r / 255, g / 255, b / 255)
        if value >= 0.12:
            lit += 1
            saturation_sum += saturation
        if saturation >= 0.27 and value >= 0.12:
            chromatic += 1
            if hue >= 337 / 360 or hue <= 16 / 360:
                red += 1
    # Allow black-and-red art, but ignore isolated red details on a neutral image.
    crimson = red >= 0.12 * 64 * 64 and red >= 0.55 * chromatic
    return crimson, (saturation_sum / lit) if lit else 0.0


if __name__ == "__main__":
    image, cache = map(Path, sys.argv[1:])
    try:
        crimson, colourfulness = analyse(image)
    except (OSError, subprocess.SubprocessError):
        crimson, colourfulness = False, None
    # First word: the palette (the shell reads "crimson" alone); then optional key=value facts.
    if crimson:
        value = "crimson\n"
    elif colourfulness is None:
        value = "wallpaper\n"
    else:
        value = f"wallpaper colourfulness={colourfulness:.3f}\n"
    if not cache.exists() or cache.read_text() != value:
        with tempfile.NamedTemporaryFile(mode="w", dir=cache.parent, delete=False) as output:
            output.write(value)
        os.replace(output.name, cache)
