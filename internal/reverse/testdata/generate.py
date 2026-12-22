"""Regenerate a two-row synthetic model and independent target chart expectations.
Uses only standard Python and the numbers below. No research or preset inputs.
"""
from pathlib import Path
from random import Random
from hashlib import sha256
from base64 import b32encode
from math import exp, cos, sin, pi
import json
import struct

OUT = Path(__file__).resolve().parent
rng = Random(6403)
chart = [[.2, .3, .4, .36, .40, .44, .2, .1, 0, 0, 0, 0, .1],
         [.8, .6, .3, .65, .56, .31, .5, 0, 0, 0, 0, 0, .2]]
b = [[0.] * 3 for _ in range(241)]
b[30] = [1, .75, .5]
b[0] = [.12, -.10, .04]
alpha = [[.003, -.002, .001, -.003, .002, .003],
         [-.001, .001, .001, .002, -.002, -.001]]


def dot(x, y):
    return sum(a * b for a, b in zip(x, y, strict=True))


def sample(i):
    ev = rng.choice([-.67, -.33, 0, .33, .67])
    h, sat, lum, hue, blue, contrast, par, cl = (rng.randint(-44, 44) for _ in range(8))
    angle, chroma = rng.randrange(360), rng.randrange(1, 35)
    temp = [0, 0, 0, 4450, 5675, 7250][i % 6]
    tilt = (i % 5) * 3 - 6
    wb = ['WhiteBalance="As Shot"', 'WhiteBalance="Custom" crs:IncrementalTemperature="3" crs:IncrementalTint="-5"',
          'WhiteBalance="Auto"'][i % 3] if not temp else f'WhiteBalance="Custom" crs:Temperature="{temp}" crs:Tint="{tilt}"'
    start, end = rng.randint(0, 18), rng.randint(230, 255)
    zone = ["", "Red", "Green", "Blue"][i % 4]
    name = f"Shared prefix for test {i:02}"
    packet = f'''<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
    crs:Name="{name}" crs:CameraProfile="Adobe Standard" crs:{wb}
    crs:Exposure2012="{ev:+.2f}" crs:Contrast2012="{contrast}" crs:ParametricDarks="{par}"
    crs:Clarity2012="{cl}" crs:HueAdjustmentRed="{h}" crs:SaturationAdjustmentBlue="{sat}"
    crs:LuminanceAdjustmentOrange="{lum}" crs:GreenHue="{hue}" crs:BlueSaturation="{blue}"
    crs:SplitToningShadowHue="{angle}" crs:SplitToningShadowSaturation="{chroma}">
    <crs:ToneCurvePV2012{zone}><rdf:Seq><rdf:li>0, {start}</rdf:li><rdf:li>255, {end}</rdf:li></rdf:Seq></crs:ToneCurvePV2012{zone}>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
'''.encode()
    path = f"sample-{i:02}.xmp"
    (OUT / path).write_bytes(packet)
    z = [0.] * 107
    z[0], z[4], z[7] = 2, 3 * ev, 1
    if temp:
        z[1:4] = [2.4, (temp - 5500) / 1300, tilt / 30]
    z[9], z[15], z[18] = contrast / 50, par / 100, .014 * cl
    for j in range(10):
        x = .025 + .95 * j / 9
        z[23 + 10 * (i % 4) + j] = 5 * ((start + x * (end - start)) / 255 - x)
    z[66], z[70] = hue / 100, blue / 100
    z[71], z[84], z[88] = .0048 * h, .0048 * sat, .0048 * lum
    z[95], z[96] = chroma / 50 * cos(angle*pi/180), chroma / 50 * sin(angle*pi/180)
    card_name = name[:10] + "-" + b32encode(sha256(packet).digest()[:5]).decode()
    return (path, card_name, z, cl)


def kernel(z, u):
    d = sum((a-b)**2 for a,b in zip(z,u))
    return 4*(2 + .22*dot(z,u) + exp(-.6*d) + 1.25*exp(-.12*d))


def design(z, clarity):
    y = []
    for i, row in enumerate(chart):
        l = dot(row[3:6], [.299, .587, .114])
        for c in range(3):
            v = row[3+c] + .06*b[0][c] + .20*(z[4]/3)*l*b[30][c]
            v += sum(kernel(z, u)*a[i*3+c] for u,a in zip(support, alpha))
            y.append(max(0, min(1, v - round(clarity/5)*.001)))
    return y[3:] + y[:3]


samples = [sample(i) for i in range(30)]
support = [samples[i][2] for i in (0, 3)]
blob = bytearray(struct.pack("<8s4I", b"RCPV3\0\0\1", 1, 1, 2, 1))


def matrix(rows):
    for row in rows:
        blob.extend(struct.pack(f"<{len(row)}d", *row))


matrix(b)
blob.extend(struct.pack("<4I", 2, 2, 1, 0))
matrix(chart)
matrix(support)
matrix(alpha)
matrix([[i*.001]*6 for i in range(-20, 21)])
matrix([[0]*90])
(OUT / "mini.bin").write_bytes(blob + sha256(blob).digest())
expected = [dict(path=path, name=name, chart=design(z, cl)) for path, name, z, cl in samples]
(OUT / "expected.json").write_bytes((json.dumps(expected, indent=1) + "\n").encode())
