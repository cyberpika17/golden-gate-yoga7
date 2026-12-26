# Make the macOS 27 stick on the Windows PC

This makes the unmodified Stambha 0.6.7 stick, to find out whether macOS 27 starts on the Yoga 7.
Built-in Wi-Fi will not work with this version.

## You need

- The Windows PC (64-bit), with about 30 GB free and internet. It downloads macOS from Apple itself.
- A USB stick of 32 GB or more. **Everything on it is erased.** Do not use the 62 GB "STELA" card: it is your Tahoe rescue disk.

## On the Windows PC

1. Unplug every other USB drive and card, then plug in the stick.
2. Open <https://github.com/garvitsurana271/stambha/releases/tag/v0.6.7> and download `stambha-0.6.7-windows-x86_64.zip`.
3. Right-click the zip, choose **Extract All**, and open the extracted folder that has `stambha.exe` in it.
4. Optional check that the download is intact. In a terminal in the folder holding the zip:

   ```powershell
   Get-FileHash .\stambha-0.6.7-windows-x86_64.zip
   ```

   It should show `6421B18E24DA5FE556DAD8F1D8505A2E8B42C16BFB0667BEDAEA60FC6F5AFF0E`.
5. Right-click Start and choose **Terminal (Admin)**. Type `cd `, a space, drag the extracted folder into the window, and press Enter. Then run:

   ```powershell
   .\stambha.exe create
   ```

6. Pick your stick by its name and size, then choose **Offline**. The version should say macOS 27.2.
7. Check the stick's name and size once more before you confirm. This is the step that erases it.
8. Wait until it says it is finished, then eject the stick. If it stops with an error, take a photo of it.

## On the Yoga 7: dry run first

1. Shut down, plug in the charger and the stick, and turn Secure Boot off if it is on.
2. Press F12 at the Lenovo logo and choose the stick.
3. Choose **Install macOS**. If it warns about the graphics card, take a photo of the message.
4. Choose the internal **1 TB Samsung** disk, not the 1 TB microSD.
5. Choose the **137.4 GB Stela** partition. Do not choose Tahoe (250 GB) or "Untitled 2" (635 GB, your backup).
   This version refuses to install over those, but check anyway.
6. On the next page, choose **Install check (dry run)**. It changes nothing.
7. Take photos of the result and stop there.

**Do not choose "Erase and Install" yet.** Send me the photos first.
