# Forward v5 numerical references

All 30 NP3 inputs come from TestV5SyntheticSources using the Go writer.
There are 25 compact inputs and five stored-curve inputs. No photo or
downloaded preset is an input. These files test conversion, not camera acceptance.

The XMPs are independent Python outputs, generated with NumPy 2.5.5 and
SciPy 1.18.1. The frozen reference used the archived Go CLI for its base
packet and eight-point stored-curve projection, then the original control
bridge, v6 point model, Look writer and v5 corrections. Only the conversion
functions ran, with synthetic inputs and local temporary paths. Trailing
line whitespace was stripped. The archived CLI added a space to compact
preset names. The current CLI preserves the source name. Look names and
UUIDs are presentation metadata, independent of the table fingerprint.

Reference source pins (SHA-256)

| Input | Digest |
| --- | --- |
| Base CLI | 277d19a2c4ded037a709391a61965adc4420ad46ea5eeeabff5335f3090d6370 |
| Assembly | b23438bd8df93ca664cae8351119a72cb7c74ddd586d8391a93d6ffe80c3dadf |
| v6 model | 1778156ec15641c730ec0d6edacf33b3716bd0f231e01bb3491cccbfd9483e31 |
| v6 parameters | 69fab84c33014cd0040cc2625749056ead2fb6ed773d1c152b9e174ae742780a |
| 17³ base | b3efe6c5ddef228f907f770bd6603d31b297f75592a90116a56e9b1b3f8d762b |
| Look writer | 83fe0d0216bc17f52574da7c5539911a35637d2f173dbb1247d6e035ea2cb651 |
| v5 corrections | 172f32b37ce1aaa0d1094802c9350e7d80abe89c3f3d8e2e9e95856e0eda83f2 |
