<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="brand/logo-dark.svg">
    <img src="brand/logo.svg" alt="speed.exe" height="56">
  </picture>
</p>

# Speed Files

**A file explorer for Windows that is a pleasure to look at.** Type to find anything on your PC, look into a file before you open it, and steer through your folders with a joystick.

![Speed Files showing a folder. A large dial on the left shows when each file was changed, a blue hand points at a text file, and the text can be read in a frame on the right.](pictures/light.png)

The big dial tells you *when*: today, yesterday, last week. The blue hand points at the file you are on. What is inside it shows on the right, so you often don't need to open it at all.

It is one small file of about 2 MB. Nothing gets installed, it has no ads and no account, and it does not send anything over the internet.

> **This is an alpha version.** It moves, renames and deletes real files. Please try it on files you have a copy of.

## Try it

1. Download the zip from the [**Releases**](../../releases) page and unpack it.
2. Open `speed-files.exe`.

It needs 64-bit Windows 10 or 11. So far it has only been tried on one PC, with Windows 11, so you would be one of the first.

Windows may warn you that the app comes from an unknown publisher, because it is not signed. If you want to go on, choose **More info**, then **Run anyway**. You can also [build it yourself](#build-it-yourself).

## What it can do

### Find while you type

There is no search box to look for. Start typing, and names from all your drives show up. It can also look for words inside text files and documents.

Small slips are fine: `lighthuose` finds the lighthouse. Names of folders count too, so `pictures boat` finds a boat inside Pictures.

| You type | You get |
| --- | --- |
| `*.jpg` | everything that ends in .jpg |
| `"old plans"` | these words, exactly like this |
| `plan -garden` | plans, but not the one of the garden |

You can also choose a kind, a time and a size, and in a folder you can change **Whole PC** to **Only in here**.

![Typing the word light shows seven things that were found, with the best match first](pictures/find.png)

### Look before you open

Photos, text, documents, slides and folders show in the frame on the right. You can scroll in it, and it remembers where you stopped. Press `Space` to see it as big as the window.

![A folder with photos, and one of them in the preview](pictures/photos.png)

Choose **Tiles** when you know a picture better than its name.

![The same folder as tiles: nine photos and more below, three in a row, each with its name](pictures/tiles.png)

**Details** says the exact size, when a photo was taken and with which camera, and who may change a file. You can make a file read only there.

### Your drives, and the room that is left

A gauge at the bottom left shows how much is free: on one drive, or on all of them together.

To see what takes the most room, right-click a drive or a folder and choose **Biggest files**.

![The first page with four drives and the free space of each. A gauge shows that 3.4 of 7.1 TB is free.](pictures/drives.png)

### Two folders side by side

Move or copy from one to the other without losing your place. There are tabs too.

![Two folders next to each other in one window](pictures/side-by-side.png)

### Four looks

Light is the one in the pictures above. The other three are red. Choose one under **Look**, or let it follow Windows: light when Windows is light, red and black when it is dark. Contrast themes work as well.

**Red and black**

![A folder in the red and black look: a black window, a bright red dial, white words and a white hand](pictures/red-and-black.png)

**Red and black, 3D buttons**

The same colours, with round buttons that stand up from the page.

![A folder with photos in the same colours, with round white buttons that have a red side below](pictures/red-and-black-3d.png)

**Red and white**

![The first page in the red and white look: a white window, a bright red dial, black words and a black hand](pictures/red-and-white.png)

### And the rest

- **The joystick.** Left goes back, right goes forward, up and down move through the files, and a press opens.
- **Everyday work.** Move, copy, rename, delete, and make or open zips.
- **Fast copying.** Many small files are copied side by side.
- **As administrator.** For programs that need it. Windows asks you first, as always.
- **Other apps.** What programs such as 7-Zip add to the right-click menu of Windows is here too.
- **Undo.** Moving, copying, renaming and deleting to the recycle bin can be taken back with `Ctrl Z`.

All files in these pictures are made up.

## What happens to your files

- A new file never takes the place of an old one by itself. If a name is taken, the new one gets a number.
- Deleting puts things in the recycle bin. Some places have none, such as shared folders. There it asks you first, because deleting is then for good.
- A move to another drive copies and checks first. Only then does the old file go.

## What it keeps on your PC

Speed Files does not send anything over the internet. It keeps a few small files in `%LOCALAPPDATA%\speed.exe`:

- a list of the names on your drives, so that it can find them at once
- your tabs, your chosen folders and your look
- `Speed Files crash.txt`, only if something went wrong

You can delete that folder at any time while the app is closed. Things you open out of a zip are put in `Speed Files opened` in your temp folder.

## Keys

| Keys | What they do |
| --- | --- |
| Just type | Find |
| `Up` `Down` `Enter` | Choose and open |
| `Alt Left` `Alt Right` `Alt Up` | Back, forward, one folder up |
| `Space` | Show it big, and back to the list |
| `Ctrl Space` | Pick more than one |
| `Alt Page Up` `Alt Page Down` | Scroll the preview |
| `Ctrl C` `Ctrl X` `Ctrl V` | Copy, cut, paste |
| `F2` `Delete` | Rename, delete |
| `Ctrl Z` `Ctrl Y` | Undo, do again |
| `Ctrl T` `Ctrl W` `Ctrl Tab` | New tab, close it, next one |
| `Ctrl Shift N` `Ctrl H` | New folder, show hidden things |

## Tell us what went wrong

Open an issue and say what you did, what you expected and what happened. If the app closed by itself, add the last lines of the crash file. To find it, paste this into the address bar of a folder:

```
%LOCALAPPDATA%\speed.exe
```

The crash file says where in the code it broke. It does not hold the names of your files. Pictures of the app do, so have a look at them before you share them.

## What we have not tried yet

- Windows 10
- screens bigger than 1280 × 1024
- graphics cards other than one from AMD
- phones on a cable, and taking out a USB drive
- files that OneDrive keeps online
- a very fast screen, such as 144 Hz
- running next to a real game
- the screen reader, by ear

If you try one of these, we would love to hear how it went.

## Build it yourself

You need [Rust](https://rustup.rs) and nothing else. The app uses no outside packages.

```
rustup toolchain install 1.101.0-x86_64-pc-windows-gnu
cd app
cargo +1.101.0-x86_64-pc-windows-gnu build --release -p speed-files
```

The app is then in `app/target/release/speed-files.exe`. `cargo test --workspace` runs the tests. They only change files they made themselves, in your temp folder, and a few of those pass through your recycle bin.

| Folder | What is in it |
| --- | --- |
| `app/files` | the app |
| `app/window` | the window, drawing and text |
| `app/base` | the list of all files, and finding in it. It only reads. |
| `app/change` | moving, copying, renaming, deleting. The rules are at the top of `lib.rs`. |
| `app/look` | a small tool that measures speed |
| `brand` | logo, icon and font |

## Licence

The code is under the [MIT licence](LICENSE).

The font is Faculty Glyphic, under the SIL Open Font License 1.1. Its text is in [`brand/fonts`](brand/fonts/faculty-glyphic-LICENSE.txt).
