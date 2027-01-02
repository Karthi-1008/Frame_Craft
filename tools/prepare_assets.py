"""Run once from the project root before building (needs Pillow)."""
import json
from pathlib import Path
from PIL import Image, ImageChops, ImageFilter

out = Path("assets/ready")
out.mkdir(parents=True, exist_ok=True)
rects = {}


def key_image(im: Image.Image, is_frame: bool):
    w, h = im.size
    r0, g0, b0, _ = im.getpixel((0, 0))
    has_magenta = r0 > 200 and b0 > 200 and g0 < 80

    r_ch, g_ch, b_ch, a_ch = im.split()

    # Build key masks at full resolution before resizing to prevent Lanczos fringes.
    if is_frame:
        max_rb = ImageChops.lighter(r_ch, b_ch)
        gdiff = ImageChops.subtract(g_ch, max_rb)
        green_core = gdiff.point(lambda v: 255 if v > 80 else 0)
        green_ring = green_core.filter(ImageFilter.MaxFilter(7))
        # Clamp green spill within a few pixels of the keyed screen opening.
        g_spill_mask = ImageChops.multiply(green_ring, gdiff.point(lambda v: 255 if v > 10 else 0))
        g_ch = Image.composite(max_rb, g_ch, g_spill_mask)
        # Soft fade on the 1px transition right next to the green screen.
        green_alpha_cut = gdiff.point(lambda v: 0 if v > 80 else (255 if v <= 20 else int((80 - v) * 255 / 60)))
        green_alpha = Image.composite(green_alpha_cut, Image.new("L", (w, h), 255), green_ring)
        a_ch = ImageChops.darker(a_ch, green_alpha)
        # Keep only strong screen pixels for bounding box calculation.
        green_bbox_mask = gdiff.point(lambda v: 255 if v > 150 else 0)
    else:
        green_bbox_mask = None

    if has_magenta:
        min_rb = ImageChops.darker(r_ch, b_ch)
        mdiff = ImageChops.subtract(min_rb, g_ch)
        mag_core = mdiff.point(lambda v: 255 if v > 70 else 0)
        mag_ring = mag_core.filter(ImageFilter.MaxFilter(7))
        mag_spill_mask = ImageChops.multiply(mag_ring, mdiff.point(lambda v: 255 if v > 8 else 0))
        r_ch = Image.composite(g_ch, r_ch, mag_spill_mask)
        b_ch = Image.composite(g_ch, b_ch, mag_spill_mask)
        mag_alpha_cut = mdiff.point(lambda v: 0 if v > 70 else (255 if v <= 15 else int((70 - v) * 255 / 55)))
        mag_alpha = Image.composite(mag_alpha_cut, Image.new("L", (w, h), 255), mag_ring)
        a_ch = ImageChops.darker(a_ch, mag_alpha)

    # Zero RGB on fully transparent pixels so downscaling never bleeds key colors.
    opaque_mask = a_ch.point(lambda v: 255 if v > 0 else 0)
    zero = Image.new("L", (w, h), 0)
    r_ch = Image.composite(r_ch, zero, opaque_mask)
    g_ch = Image.composite(g_ch, zero, opaque_mask)
    b_ch = Image.composite(b_ch, zero, opaque_mask)

    keyed = Image.merge("RGBA", (r_ch, g_ch, b_ch, a_ch))

    # Clear the generator's sparkle mark only when the bottom-right corner is background,
    # never cutting holes out of opaque artwork (such as frame_phone's sleeve).
    if has_magenta:
        box = (int(w * 0.92), int(h * 0.88), w, h)
        corner_a = a_ch.crop(box)
        data = corner_a.get_flattened_data()
        transparent = sum(1 for v in data if v == 0)
        if transparent >= len(data) * 0.90:
            keyed.paste((0, 0, 0, 0), box)

    rect = None
    if green_bbox_mask is not None:
        bbox = green_bbox_mask.getbbox()
        if bbox:
            x0, y0, x1, y1 = bbox
            sx, sy = 1280 / w, 720 / h
            # Expand slightly so video edges tuck cleanly behind anti-aliased bezels.
            rx0 = max(0, (int(x0 * sx) - 2) // 2 * 2)
            ry0 = max(0, (int(y0 * sy) - 2) // 2 * 2)
            rx1 = min(1280, (int(x1 * sx) + 3) // 2 * 2)
            ry1 = min(720, (int(y1 * sy) + 3) // 2 * 2)
            rect = [rx0, ry0, (rx1 - rx0) // 2 * 2, (ry1 - ry0) // 2 * 2]

    return keyed, rect


for src in sorted(Path("assets/raw").glob("*.png")):
    name = src.stem
    im = Image.open(src).convert("RGBA")
    is_frame = name.startswith("frame_")
    im, rect = key_image(im, is_frame)
    if is_frame:
        im = im.resize((1280, 720), Image.LANCZOS)
        if rect is not None:
            rects[name] = rect
    else:
        im.thumbnail((640, 640), Image.LANCZOS)
    im.save(out / src.name, optimize=True)

(out / "frames.json").write_text(json.dumps(rects, indent=2))

# Generate multi-size Windows executable icon (.ico) from icon.png.
icon_png = out / "icon.png"
if icon_png.exists():
    icon_src = Image.open(icon_png).convert("RGBA")
    icon_src.save(
        out / "framecraft.ico",
        format="ICO",
        sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
    )

# Optimize supplied brand logos into small 128x128 PNGs under assets/ready/brand/.
import base64
import re
from PIL import ImageDraw

brand_src = Path("assets/brand")
brand_out = out / "brand"
brand_out.mkdir(parents=True, exist_ok=True)
for fname in ("telegram.png", "whatsapp.png", "x.png"):
    bp = brand_src / fname
    if bp.exists():
        bim = Image.open(bp).convert("RGBA")
        bim.thumbnail((128, 128), Image.LANCZOS)
        bim.save(brand_out / fname, optimize=True)

ig_svg = brand_src / "instagram.svg"
if ig_svg.exists():
    m = re.search(r"data:image/(png|jpeg|jpg);base64,([A-Za-z0-9+/=\s]+)", ig_svg.read_text(encoding="utf-8", errors="ignore"))
    if m:
        raw = base64.b64decode(re.sub(r"\s+", "", m.group(2)))
        tmp_ig = brand_out / "_ig_tmp.bin"
        tmp_ig.write_bytes(raw)
        grad = Image.open(tmp_ig).convert("RGBA").resize((512, 512), Image.LANCZOS)
        tmp_ig.unlink()
        mask = Image.new("L", (512, 512), 0)
        ImageDraw.Draw(mask).rounded_rectangle((16, 16, 496, 496), radius=118, fill=255)
        ig_im = Image.new("RGBA", (512, 512), (0, 0, 0, 0))
        ig_im.paste(grad, (0, 0), mask)
        d = ImageDraw.Draw(ig_im)
        d.rounded_rectangle((108, 108, 404, 404), radius=78, outline=(255, 255, 255, 255), width=30)
        d.ellipse((182, 182, 330, 330), outline=(255, 255, 255, 255), width=30)
        d.ellipse((340, 146, 376, 182), fill=(255, 255, 255, 255))
        ig_im.resize((128, 128), Image.LANCZOS).save(brand_out / "instagram.png", optimize=True)

logo_mark = out / "logo_mark.png"
if logo_mark.exists():
    om = Image.open(logo_mark).convert("RGBA")
    om.thumbnail((128, 128), Image.LANCZOS)
    om.save(brand_out / "original.png", optimize=True)

# Tightly crop logo_wide.png into logo_header.png (aspect ~3.58:1, zero vertical squashing).
logo_wide = out / "logo_wide.png"
if logo_wide.exists():
    lw = Image.open(logo_wide).convert("RGBA")
    bbox = lw.getbbox()
    if bbox:
        cropped = lw.crop(bbox)
        out_h = 100
        out_w = round(cropped.size[0] * out_h / cropped.size[1])
        cropped.resize((out_w, out_h), Image.LANCZOS).save(out / "logo_header.png", optimize=True)
