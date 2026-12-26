# Forward v5 snapshots

All 30 NP3 inputs come from TestV5SyntheticSources using the Go writer.
There are 25 compact inputs and five stored-curve inputs. No photo or
downloaded preset is an input.

The XMPs are snapshots of the Go converter's own output, so they show when
a conversion changes, not whether it is right. The independent check of the
color model is `internal/lut/v5/testdata/looks.json`. After an intended
change, write them again from this folder and review the differences.

```sh
for f in *.np3; do recipe convert "$f" -t xmp --engine v5 --overwrite -o "${f%.np3}.xmp"; done
```
