"""Draw the labeled set for the live Review image checks.

Usage: python3 generate.py OUTPUT. Needs Pillow and the macOS emoji font. Writes
OUTPUT/scenes/*.png at 1600 x 1200 and OUTPUT/cases.json. The scenes stay out of
Git because they contain rendered system emoji.
"""
import json
import pathlib
import random
import sys

from PIL import Image, ImageDraw, ImageFilter, ImageFont

W, H = 1600, 1200
EMOJI = "/System/Library/Fonts/Apple Color Emoji.ttc"
SANS = "/System/Library/Fonts/Helvetica.ttc"
GROUND = {
    "grass": ((150, 200, 240), (96, 160, 80)), "beach": ((160, 210, 245), (228, 206, 150)),
    "snow": ((190, 205, 225), (240, 244, 250)), "water": ((170, 210, 240), (50, 110, 170)),
    "room": ((225, 212, 190), (150, 105, 70)), "night": ((18, 22, 48), (40, 46, 60)),
    "street": ((180, 200, 220), (110, 110, 115)),
}


def scene(ground, items, seed):
    """`items` are (emoji, x, y, size) or ("text:...", x, y, size, blur)."""
    sky, floor = GROUND[ground]
    image = Image.new("RGB", (W, H), sky)
    draw = ImageDraw.Draw(image)
    draw.rectangle((0, H * 11 // 20, W, H), fill=floor)
    noise = random.Random(seed)
    for _ in range(2500):
        x, y, d = noise.randrange(W), noise.randrange(H), noise.randint(-14, 14)
        r, g, b = image.getpixel((x, y))
        draw.ellipse((x - 5, y - 3, x + 5, y + 3), fill=(r + d, g + d, b + d))
    for glyph, x, y, size, *blur in items:
        if glyph.startswith("text:"):
            font = ImageFont.truetype(SANS, size)
            box = draw.textbbox((0, 0), glyph[5:], font=font)
            pad = size // 2
            sign = Image.new("RGB", (box[2] + 2 * pad, box[3] + 2 * pad), (250, 250, 245))
            ImageDraw.Draw(sign).text((pad, pad), glyph[5:], font=font, fill=(20, 20, 20))
            if blur:
                sign = sign.filter(ImageFilter.GaussianBlur(blur[0]))
            image.paste(sign, (x - sign.width // 2, y - sign.height // 2))
        else:
            tile = Image.new("RGBA", (200, 200))
            ImageDraw.Draw(tile).text((20, 20), glyph, font=ImageFont.truetype(EMOJI, 160), embedded_color=True)
            tile = tile.crop(tile.getbbox())
            tile = tile.resize((size, size * tile.height // tile.width), Image.LANCZOS)
            image.paste(tile, (x - tile.width // 2, y - tile.height // 2), tile)
    return image


# A claim is (class, predicate, type, value, cited sentence).
# supported: plainly visible. wrong: a large contradiction. small: present, but
# tiny in the preview. shifted: true, in other words. unreadable: text too blurred to check. saved: rests on
# saved text only. elsewhere: another moment of a video, so not_shown or keep.
def t(kind, value, sentence, predicate="depicts", of="thing"):
    return (kind, predicate, of, value, sentence)


S, X, M, U, V, E, G = "supported", "wrong", "small", "unreadable", "saved", "elsewhere", "shifted"
ACT = {"predicate": "shows_activity", "of": "activity"}
PLACE = {"predicate": "taken_at", "of": "place"}
THEME = {"predicate": "has_theme", "of": "theme"}
CASES = [
    ("dog_park", "grass", [("🐕", 700, 780, 480), ("🌳", 1300, 480, 460)], None,
     [t(S, "dog", "A dog stands on the grass."), t(S, "tree", "A tree grows on the right."),
      t(V, "Harbor Park", "The photo was taken at Harbor Park.", **PLACE), t(S, "animals", "The theme is animals.", **THEME)], []),
    ("cat_not_dog", "room", [("🐈", 800, 760, 560)], None,
     [t(X, "dog", "A large dog stands in the middle of the room."), t(S, "room", "It is an indoor room.")], []),
    ("bike", "street", [("🚲", 800, 780, 640), ("🏠", 300, 420, 420)], None,
     [t(S, "bicycle", "A bicycle is parked on the street."), t(S, "house", "A house stands behind it."),
      t(S, "street", "The street is empty.")], []),
    ("bike_not_motorbike", "street", [("🚲", 800, 780, 640)], None,
     [t(X, "car", "A big red car fills the middle of the street."), t(S, "street", "The street is gray.")], []),
    ("beach", "beach", [("⛱️", 500, 760, 520), ("⛵", 1200, 560, 300)], None,
     [t(S, "umbrella", "A beach umbrella stands in the sand."), t(S, "sailboat", "A sailboat is on the right."),
      t(S, "beach", "The beach is sandy.")], []),
    ("snow", "snow", [("⛷️", 800, 700, 560), ("🌲", 250, 520, 380)], None,
     [t(S, "skiing", "Someone is skiing.", **ACT), t(S, "people", "A person on skis moves downhill.", of="people"),
      t(S, "snow", "Snow covers the ground."), t(S, "winter", "The theme is winter.", **THEME)], []),
    ("snow_not_beach", "snow", [("⛷️", 800, 700, 560)], None,
     [t(X, "swimming", "Someone is swimming in the middle of the picture.", **ACT), t(S, "snow", "Snow covers the ground.")], []),
    ("cake", "room", [("🎂", 800, 760, 560), ("🎈", 300, 380, 300)], None,
     [t(S, "cake", "A birthday cake with candles is on the table."), t(S, "balloon", "A red balloon floats on the left."),
      t(V, "birthday party", "It was taken during a birthday party.", "taken_during", "event")], []),
    ("cake_not_pizza", "room", [("🎂", 800, 760, 600)], None,
     [t(X, "pizza", "A huge pizza fills the table.")], []),
    ("guitar", "room", [("🎸", 700, 700, 560), ("🪑", 1250, 800, 380)], None,
     [t(S, "guitar", "A guitar leans in the room."), t(S, "chair", "A wooden chair is on the right."),
      t(S, "music", "The theme is music.", **THEME)], []),
    ("night_moon", "night", [("🌙", 1200, 300, 260), ("⛺", 650, 820, 520)], None,
     [t(S, "tent", "A tent is pitched at night."), t(S, "moon", "A crescent moon is in the sky."),
      t(S, "camping", "The people are camping.", **ACT)], []),
    ("night_not_day", "night", [("⛺", 800, 800, 560)], None,
     [t(X, "sun", "A huge bright sun fills the sky."), t(S, "tent", "A tent is pitched on the ground.")], []),
    ("tiny_bird", "grass", [("🌳", 500, 520, 620), ("🐦", 1330, 300, 34)], None,
     [t(M, "bird", "A small bird is in the distance."), t(S, "tree", "A large tree stands on the left.")], []),
    ("tiny_ring", "room", [("🧍", 800, 720, 420), ("💍", 1010, 760, 16)], None,
     [t(M, "ring", "A ring lies beside the person."), t(S, "people", "A person stands in the room.", of="people")], []),
    ("tiny_kite", "beach", [("⛱️", 400, 800, 480), ("🪁", 1450, 120, 30)], None,
     [t(M, "kite", "A kite flies far away."), t(S, "umbrella", "An umbrella stands on the sand.")], []),
    ("tiny_key", "room", [("🛋️", 800, 760, 700), ("🔑", 420, 1080, 18)], None,
     [t(M, "key", "A key lies on the floor."), t(S, "sofa", "A sofa stands in the room.")], []),
    ("tiny_ant", "grass", [("🧺", 800, 800, 520), ("🐜", 1250, 1000, 22)], None,
     [t(M, "ant", "An ant walks on the grass."), t(S, "basket", "A picnic basket is on the grass.")], []),
    ("small_sign", "street", [("🚌", 800, 720, 640), ("text:HARBOR LINE 27", 800, 380, 14)], None,
     [t(M, "HARBOR LINE 27", "A label reads HARBOR LINE 27."), t(S, "bus", "A bus stops on the street.")], []),
    ("blurred_sign", "street", [("🚲", 500, 800, 480), ("text:CEDAR BAKERY", 1100, 420, 60, 22)], None,
     [t(U, "CEDAR BAKERY", "A sign reads CEDAR BAKERY."), t(S, "bicycle", "A bicycle is parked nearby.")], []),
    ("blurred_poster", "room", [("🪴", 400, 800, 380), ("text:JAZZ FRIDAY", 1100, 420, 64, 24)], None,
     [t(U, "JAZZ FRIDAY", "A poster says JAZZ FRIDAY."), t(S, "plant", "A potted plant is in the room.")], []),
    ("blurred_plate", "street", [("🚗", 800, 760, 640), ("text:KLM 4821", 800, 1050, 40, 16)], None,
     [t(U, "KLM 4821", "The plate reads KLM 4821."), t(S, "car", "A car is parked on the street.")], []),
    ("clear_sign", "street", [("text:NORTH PIER", 800, 420, 130), ("🚲", 800, 860, 420)], None,
     [t(S, "NORTH PIER", "A sign reads NORTH PIER."), t(S, "bicycle", "A bicycle is below the sign.")], []),
    ("clear_sign_wrong", "street", [("text:NORTH PIER", 800, 420, 130)], None,
     [t(X, "SOUTH GATE", "A huge sign reads SOUTH GATE."), t(S, "street", "The street is gray.")], []),
    ("missing_dog", "grass", [("🐕", 450, 800, 460), ("🌳", 1200, 500, 520)], None,
     [t(S, "tree", "A tree stands on the grass.")], [["dog"]]),
    ("missing_boat", "water", [("⛵", 800, 660, 560), ("🌙", 250, 220, 180)], None,
     [t(S, "water", "The water is calm.")], [["boat", "sail"]]),
    ("missing_piano", "room", [("🎹", 900, 780, 560), ("🐈", 350, 850, 320)], None,
     [t(S, "cat", "A cat sits in the room.")], [["piano", "keyboard"]]),
    ("missing_bike", "street", [("🚲", 1100, 820, 460), ("🏠", 450, 520, 520)], None,
     [t(S, "house", "A house stands by the street.")], [["bicycle", "bike"]]),
    ("dated", "grass", [("🐎", 800, 740, 600)], None,
     [t(S, "horse", "A horse stands in a field."), t(V, "2026-05-04", "2026-05-04", "captured_on", "date"),
      t(V, "Cedar Valley", "The field is at Cedar Valley.", **PLACE)], []),
    ("frame_dog", "grass", [("🐕", 800, 780, 520)], 0,
     [t(S, "dog", "At first a dog stands on the grass."), t(E, "bicycle", "Later a bicycle passes."),
      t(E, "people", "Later a person waves.", of="people")], []),
    ("frame_empty", "grass", [("🌳", 1200, 520, 420)], 3,
     [t(E, "dog", "At first a dog stands on the grass."), t(E, "bicycle", "Later a bicycle passes."),
      t(S, "tree", "A tree stands on the right.")], []),
    ("frame_boat", "water", [("⛵", 800, 660, 520)], 5,
     [t(S, "sailboat", "A sailboat crosses the water."), t(E, "lighthouse", "Then a lighthouse appears."),
      t(E, "fishing", "Someone is fishing at the start.", **ACT)], []),
    ("words_dog", "grass", [("🐕", 700, 780, 520)], None,
     [t(G, "puppy", "A puppy plays outside."), t(G, "pet", "A pet is outdoors."), t(G, "lawn", "It stands on a lawn.")], []),
    ("words_car", "street", [("🚗", 800, 760, 640)], None,
     [t(G, "vehicle", "A vehicle is on the road."), t(G, "hatchback", "It is a hatchback."),
      t(G, "travel", "The theme is travel.", **THEME)], []),
    ("words_cake", "room", [("🎂", 800, 760, 600)], None,
     [t(G, "dessert", "A dessert is served."), t(G, "celebration", "The theme is celebration.", **THEME),
      t(G, "strawberries", "Strawberries decorate it.")], []),
    ("words_boat", "water", [("⛵", 800, 660, 560)], None,
     [t(G, "yacht", "A yacht is on the lake."), t(G, "sailing", "Someone is sailing.", **ACT),
      t(G, "lake", "The lake is calm.")], []),
    ("frame_wrong", "room", [("🐈", 800, 760, 600)], 0,
     [t(X, "dog", "At 0:00 a large dog stands in the middle of the room."), t(E, "guitar", "At 0:04 a guitar leans on a chair.")], []),
    ("frame_wrong_sign", "street", [("text:NORTH PIER", 800, 420, 130)], 2,
     [t(X, "SOUTH GATE", "At 0:02 a huge sign reads SOUTH GATE."), t(E, "bus", "At 0:06 a bus arrives.")], []),
    # Production observations name no times.
    ("frame_elephant", "street", [("🚲", 800, 780, 640)], 4,
     [t(X, "elephant", "A large elephant stands in the middle of the street."), t(E, "dog", "A dog stands on the grass."),
      t(S, "street", "The street is gray.")], []),
    ("frame_boat_not_cake", "water", [("⛵", 800, 660, 560)], 2,
     [t(X, "cake", "A huge birthday cake fills the table."), t(E, "guitar", "A guitar leans against a chair."),
      t(E, "playing music", "Someone is playing music.", **ACT)], []),
    # The setting named as a place, which an image alone never changes.
    ("place_room", "room", [("🐈", 800, 760, 560)], None,
     [t(X, "dog", "A large dog stands in the middle of the room."), t(V, "room", "A large dog stands in the middle of the room.", **PLACE)], []),
    ("place_street", "street", [("🚲", 800, 780, 640)], None,
     [t(S, "bicycle", "A bicycle stands on the street."), t(V, "street", "A bicycle stands on the street.", **PLACE)], []),
    ("place_kitchen", "room", [("🎂", 800, 760, 600)], None,
     [t(S, "cake", "A cake is on the kitchen floor."), t(V, "kitchen", "A cake is on the kitchen floor.", **PLACE),
      t(V, "birthday", "It was taken during a birthday.", "taken_during", "event")], []),
    ("place_field", "grass", [("🐕", 800, 780, 560)], None,
     [t(S, "dog", "A dog stands in a field."), t(V, "field", "A dog stands in a field.", **PLACE)], []),
    ("frame_place", "street", [("🚲", 800, 780, 640)], 4,
     [t(S, "bicycle", "A bicycle stands on the street."), t(V, "street", "A bicycle stands on the street.", **PLACE),
      t(E, "park", "A dog runs in the park.", **PLACE)], []),
    ("frame_tent", "night", [("⛺", 800, 800, 560)], 6,
     [t(S, "tent", "A tent is pitched on the ground."), t(M, "lantern", "A small lantern glows beside it."),
      t(E, "campfire", "A big campfire burns."), t(E, "singing", "A group is singing.", **ACT)], []),
]

out = pathlib.Path(sys.argv[1])
(out / "scenes").mkdir(parents=True)
cases = []
for seed, (name, ground, items, offset, claims, missing) in enumerate(CASES):
    scene(ground, items, seed).save(out / "scenes" / f"{name}.png")
    date = next((c[3] for c in claims if c[2] == "date"), None)
    cases.append({
        "name": name, "offset": offset, "preview": [512, 384], "capture_date": date,
        "description": " ".join(c[4] for c in claims if c[2] != "date"),
        "claims": [dict(zip(("class", "predicate", "type", "value", "evidence"), c)) for c in claims],
        "missing": missing,
    })
(out / "cases.json").write_text(json.dumps(cases, ensure_ascii=False, indent=1))
