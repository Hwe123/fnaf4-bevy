"""Run from the project root with opencv-python-headless and numpy."""
from pathlib import Path
import cv2 as cv
import numpy as np

out = Path("motion")
out.mkdir(exist_ok=True)
cv.setNumThreads(4)
dis = cv.DISOpticalFlow_create(cv.DISOPTICAL_FLOW_PRESET_MEDIUM)
dis.setFinestScale(0)
dis.setVariationalRefinementIterations(8)

def load(i):
    image = cv.imread(f"game/{i:04}.png", cv.IMREAD_GRAYSCALE)
    # Bring out texture in shadow for tracking only.
    return cv.LUT(image, np.uint8(255*(np.arange(256)/255)**0.55))

def flow(a,b):
    v = dis.calc(a,b,None)
    v = cv.resize(v, (512,384), interpolation=cv.INTER_AREA)
    # Square-root encoding gives subpixel precision around zero.
    return np.uint8(np.clip(np.rint(128+np.sign(v)*np.sqrt(np.abs(v)*64)),1,255))

import json
for ids in json.loads(Path("src/clips.json").read_text()):
    for left,right in zip(ids,ids[1:]):
        path = out/f"{left}-{right}.flow"
        if path.exists() and path.stat().st_size == 512*384*4:
            continue
        a,b = load(left),load(right)
        packed = np.dstack((flow(a,b),flow(b,a)))
        path.write_bytes(packed.tobytes())
    print(ids[0], flush=True)
