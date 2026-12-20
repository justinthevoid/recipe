# Troubleshooting

**You need** the file you downloaded, plus your camera or Adobe app. Allow about 3 minutes. Start with the problem you see.

## The camera can't see the file

- **Check your model.** A Z fc can read some .NP3 files. It lacks the Flexible Color tools Recipe uses. [Check your model and firmware.](../camera-support.md)
- **Check the update.** Open **Setup menu → Firmware version**. For Flexible Color, you need **C** 2.00 on the Z f, 3.00 on the Z8 or 5.30 on the Z9. If yours is older, follow [Nikon’s update steps for your model](https://downloadcenter.nikonimglib.com/en/index.html).
- **Check the card.** On a Z f, look at **Photo shooting menu → Primary slot selection**. Put the file on that card. On a Z5II or Z9, use Slot 1.
- **Check the folder.** Open the card on your computer. Open **NIKON → CUSTOMPC** and check that your .NP3 is there.
- **Check the file type.** Show file extensions on your computer. An .xmp with a new name won’t work. Convert it to .NP3 first.

[IMAGE: The card’s NIKON folder with CUSTOMPC open and the downloaded file selected.]

Still stuck? Try copying the look to the card with NX Studio.

1. Insert a card you already use in the camera.
2. In NX Studio, click the **Custom Picture Control** button on the toolbar. Choose **Import Custom Picture Control → Import from file**. Pick the .NP3 and click **OK**.
3. Click **Custom Picture Control** again. Choose **Export Custom Picture Control**. Select your look and click **Export to card**.
4. [Load the look on the camera.](nikon-memory-card.md#save-the-look-and-use-it)

## All nine slots are full

Back up a look before you replace it. Under **Manage Picture Control → Load/save**, choose **Copy to card**. Pick the look and a free number. Check the copy on your computer before you reuse the slot.

## I saved the look but my photos haven't changed

Choose the look under **Photo shooting menu → Set Picture Control**. For color on the Z f, turn the **photo/video selector** from **B&W** to the camera icon. Check a new JPEG.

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
