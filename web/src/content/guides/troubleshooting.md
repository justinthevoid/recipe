# Troubleshooting

**You need** the file you downloaded, plus your camera or Adobe app. Allow about 3 minutes. Start with the problem you see.

## The camera can't see the file

- **Check your model.** Recipe files need **Flexible Color**. Some cameras, like the Z50 and Z fc, can read other .NP3 files but lack this feature.
- **Check the firmware.** Open **Setup menu → Firmware version**. Compare the **C** number with the [minimum for your model](../camera-support.md#what-you-need-firmware).
- **Check the card.** The Z5II and Z9 read Slot 1. If [your model uses the primary card](../camera-support.md), check **Photo shooting menu → Primary slot selection**.
- **Check the folder.** Open the card on your computer. Open **NIKON → CUSTOMPC** and check that your .NP3 is there.
- **Check the file type.** Show file extensions on your computer. An .xmp with a new name won’t work. Convert it to .NP3 first.

[IMAGE: The card’s NIKON folder with CUSTOMPC open and the downloaded file selected.]

Still stuck? [Try copying the look to the card with NX Studio](nx-studio.md#copy-the-look-to-a-card).

## I can't find my look in NX Studio

Open a Nikon RAW photo (.NEF) shot in **SDR**. A JPEG won’t give you the same **Picture Control** tools.

Open **Adjustments → Basic Edit Palettes → Picture Control**. If you can change **Color Reproduction Process**, choose **Latest Picture Control**. This lets you use newer looks on RAW shots from older cameras.

If the setting is fixed, leave it as it is. Check the **Picture Control** list for your look. If it’s missing, [check the import steps](nx-studio.md#import-the-look).

## All nine slots are full

Back up a look before you replace it. Under **Manage Picture Control → Load/save**, choose **Copy to card**. Pick the look and a free number. Check the copy on your computer before you reuse the slot.

On the **ZR**, the built-in **CineBias_RED** look in **C-1** can’t be copied to a card.

## I saved the look but my photos haven't changed

Choose the look under **Photo shooting menu → Set Picture Control**. Take a new shot and check the JPEG. If the camera only lists black-and-white looks, check [the notes for your model](../camera-support.md#camera-notes).

## The cloud look hasn't arrived

Turn on camera sign-in on the Nikon Imaging Cloud site. On the camera, check **Network menu → Nikon Imaging Cloud → Connect to Nikon Imaging Cloud**. Choose **ON** and join Wi-Fi. [Finish the download on the camera.](nikon-imaging-cloud.md)

## I can't find my preset

Open a raw photo from your camera. Some presets need a raw file. Look for the preset name in **User Presets**. In Lightroom, open **Yours** first.

In Classic, open **Preferences** from **Edit** on Windows or **Lightroom Classic** on Mac. Click **Presets**. Turn on **Show Partially Compatible Develop Presets** to see looks that can apply only some edits.

Check the file you picked. An .xmp beside a raw photo may hold edits for that one shot. Use the preset from Recipe. [Camera Raw](camera-raw.md) takes a ZIP for import. [Lightroom mobile](lightroom.md) takes the loose .xmp.

## The colors are off

Check **Profile** on the raw file. If the preset asks for a profile you don’t have, try a profile listed for that camera. [Compare the result with the Nikon JPEG.](why-it-might-look-different.md)

## If it didn't work

Try a second look on the same camera or photo. If only one fails, keep both files and note the error. Recheck [the card file](troubleshooting.md#the-camera-cant-see-the-file) or [the Adobe preset](troubleshooting.md#i-cant-find-my-preset).
