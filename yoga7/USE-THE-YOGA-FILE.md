# Update the stick and test Wi-Fi

This replaces only Stambha's start-up file on the stick. The macOS files on it stay.
Use the new file, `stambha-0.6.7-yoga2.efi`. The older `stambha-0.6.7-yoga.efi` has no Wi-Fi test.

## Part 1: on the Windows PC

1. Put the new file in the extracted folder that has `stambha.exe` in it. Either:
   - copy `stambha-0.6.7-yoga2.efi` from the `stambha-0.6.7-yoga2` folder, or
   - download `yoga2-part1.bin` and `yoga2-part2.bin` into that folder. Step 4 joins them.
2. Unplug every other USB drive, then plug in the Stambha stick.
3. Right-click Start and choose **Terminal (Admin)**. Type `cd `, a space, drag the folder in, press Enter.
4. **Only if you downloaded the two parts**, run these to join and unpack them:

   ```powershell
   cmd /c copy /b yoga2-part1.bin+yoga2-part2.bin yoga2.zip
   ```

   ```powershell
   Expand-Archive .\yoga2.zip -DestinationPath .
   ```

5. Check that the file arrived undamaged:

   ```powershell
   Get-FileHash .\stambha-0.6.7-yoga2.efi
   ```

   It must show `6D825DC5735F487DC7E41E5173F8C541CCFAA289920B3FAFE07E26A47CAA69D0`. If not, copy or download it again.
6. See what would change, without changing anything:

   ```powershell
   .\stambha.exe update --efi .\stambha-0.6.7-yoga2.efi --dry-run
   ```

7. If that shows no error and names the Stambha stick, do it:

   ```powershell
   .\stambha.exe update --efi .\stambha-0.6.7-yoga2.efi
   ```

8. Eject the stick.

To go back to the official version: `.\stambha.exe update`

## Part 2: on the Yoga

1. Shut down, plug in the charger and the stick. Press F12 at the Lenovo logo and choose the stick.
2. On the start screen press **W** and save your home Wi-Fi network and password. That screen only saves them; it does not test them.
3. Choose **Install macOS**, then the internal **1 TB Samsung** disk, then the **137.4 GB Stela** partition.
   Do not choose Tahoe (250 GB) or "Untitled 2" (635 GB, your backup).
4. Choose **Install check (dry run)**. It installs nothing and does not write to your disks. The Wi-Fi test can add up to about 2 minutes.
5. Take a photo of the result, including the line that starts with **Wi-Fi check**, and send it to me.

**Do not choose "Erase and Install" yet.** It permanently wipes the partition you chose.

## What the Wi-Fi line means

| Line starts with | Meaning |
|---|---|
| `Wi-Fi check PASS` | The card joined your network and the network answered |
| `Wi-Fi check PARTLY` | Some of it works; the rest of the line says what did not |
| `Wi-Fi check FAIL` | It did not work; the rest of the line says where it stopped |
| `Wi-Fi check not made` | No network was saved. Press W, save one, and repeat |

Any of these is useful, so send the photo even if it fails.
