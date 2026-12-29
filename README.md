<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="brand/logo-dark.svg">
    <img src="brand/logo.svg" alt="speed.exe" height="56">
  </picture>
</p>

# Speed Files

**A file explorer for Windows that you know how to use the moment it opens.** Type to find anything on your PC, look into a file before you open it, and always see what you can do next.

![Speed Files showing a folder. A panel on the left asks What do you want to do and offers things like Open it, Rename it and Copy it. The files are tiles with coloured drawings, and the text of the picked file can be read in a thick yellow frame on the right.](pictures/documents.png)

On the left it asks **What do you want to do?** and offers what fits the thing you picked. Your folders and drives are right below. Your files are in the middle, and a look inside the one you picked is on the right. Everything stays in its place, so you never have to search for a button.

It is one small file of less than 6 MB. Nothing gets installed, it has no ads and no account, and it does not send anything over the internet.

> **This is an alpha version.** It moves, renames and deletes real files. Please try it on files you have a copy of.

## Try it

1. Download the zip from the [**Releases**](../../releases) page and unpack it.
2. Open `speed-files.exe`.

It needs 64-bit Windows 10 or 11. So far it has only been tried on one PC, with Windows 11, so you would be one of the first.

Windows may warn you that the app comes from an unknown publisher, because it is not signed. If you want to go on, choose **More info**, then **Run anyway**. You can also [build it yourself](#build-it-yourself).

## What it can do

### Find while you type

Just start typing, wherever you are, and names from all your drives show up. It can also look for words inside your files: text, PDF, Word, Excel, PowerPoint, OpenOffice, e-books, mails and more. Change **In names** to **Inside files** for that.

Small slips are fine: `lighthuose` finds the lighthouse. Names of folders count too, so `pictures boat` finds a boat inside Pictures.

| You type | You get |
| --- | --- |
| `*.jpg` | everything that ends in .jpg |
| `"old plans"` | these words, exactly like this |
| `plan -garden` | plans, but not the one of the garden |

You can also choose a kind, a time and a size, and in a folder you can change **Whole PC** to **Only in here**. A search you need often can stay on the left: choose **Keep this search**.

![Typing the word light shows seven things that were found, with the word marked in yellow in their names](pictures/find.png)

### Look before you open

Photos, text, documents, slides and folders show in the yellow frame on the right. You can scroll in it, and it remembers where you stopped. Press `Space` to see it as big as the window.

![A folder with photos as tiles, and one of them in the preview](pictures/photos.png)

See a folder as **Tiles**, as a **List**, as **Big** pictures, or **One by one**, which is good for going through photos.

![One photo large in the middle, with the next ones in a row below it](pictures/one-by-one.png)

**Details** says the exact size, when a photo was taken and with which camera, and who may change a file. You can make a file read only there.

### Where did it go?

Right-click beside your files and choose **Where did it go?** You see what was moved, renamed or deleted, when, and where it is now. What is in the recycle bin can be put back from there. The search tells you too, if you look for a file that has another name now.

![The page Where did it go? lists a deleted folder and two deleted files. One is in the recycle bin, the others are held by the safety net and can come back.](pictures/where-did-it-go.png)

**The safety net** is off until you turn it on, on that page. Then a file that was deleted for good can come back for 30 days, also if another app deleted it. It holds the files in Desktop, Documents, Downloads, Pictures, Music, Videos and the folders you pinned, but not files over 2 GB, files that are kept online, or anything on drives you pull out. It holds a file as it was last, not how it was before you changed it. For documents there are **Older versions**, below. Neither replaces a copy on another drive.

It works by giving each file a second name in a hidden folder on the same drive. That takes no extra room. But a file you delete only frees its room when the net lets go of it: after 30 days, when the drive is nearly full, or when you say so.

**Look further back** reads the list that Windows itself keeps of changes on your drives. Windows asks you for an administrator's yes. How far back it goes is different for every drive, from an hour to months.

### What happened here?

Right-click a folder, or beside your files, and choose **What happened here?** You see what came, what was changed and what left, day by day, with the newest on top. It says where things came from, if that is known: another folder, a website, a zip or your phone. A folder you copied with everything in it is one line.

![The page What happened here? for a folder called Bakery. Today a document got another name, a list was moved to Archive, a drawing came from Downloads, and one file is new. Yesterday a price list was changed and a contract came.](pictures/what-happened.png)

It uses what Windows and your drives keep anyway, so nothing new is written down for it. **How is this known?** on that page says where each answer comes from. Of several changes to a file only the last one shows. When something was moved is known for hours on a busy drive and for months on a quiet one. Nobody can tell from it who did it.

### Where is this from?

Right-click a file or a folder and choose **Where is this from?** You see the website it was downloaded from, the drive or phone it was copied from, the zip it was in, and the names that are written in it: who made it, who saved it last, with which app or camera, and who signed it.

Windows does not write down which drive a file came from. So Speed Files knows it for what you copy or move with it, since version 0.1.16.

### Check for viruses

Right-click a file, a folder or a drive. The antivirus that is on your PC looks at it, whichever it is, and Speed Files changes nothing. If there is none, or it is off, it says that nothing was checked.

Windows Defender and ESET are asked through their own checkers. Any other antivirus is shown the files one by one, through Windows. That is a lighter look than a full scan in its own window, and files over 256 MB are left out. It says how many were.

For a single file you can also open its page on VirusTotal, where about 70 checkers say what they think of it. Only the number that belongs to the file (SHA-256) goes there, never the file. **Second opinion** opens the page of ESET's free scanner, which looks through a PC once and does not keep watch.

### Folders that tidy themselves

Right-click a folder and choose **Tidy this folder**. Say which files get a folder of their own, for example videos in Downloads. You see how many there are before anything moves. Do it once, or keep it tidy: then every new file is put away as soon as it is whole, as long as Speed Files is open. Undo puts everything back.

Right-click a USB drive and choose **When this is plugged in** to say what should happen then: copy what is new on it to your PC, or the other way round. It only copies, and where both have a file, the newer one takes the place of the older. The older one goes to the recycle bin, but most USB drives have none: there it is gone.

### Automations, in plain English

Say what should happen by itself, the way you would say it to a person:

- `Move photos from Downloads to Pictures`
- `Copy everything from Documents to "D:\Backup" every day at 18:00`
- `Delete zips older than 30 days from Downloads`

![Writing an automation. The sentence Move photos from Downloads to Pictures every day at 18:00 is coloured: what to do, which files and which folders each have a colour of their own. Below it stands what was understood and which files that is right now.](pictures/automation.png)

While you type, what to do, which files, the folders and the time each get a colour. Words that Speed Files does not know get a red line, and as long as there are any, nothing starts. Before you press **Start**, it says what it understood and which files that is right now. You can also choose the folders instead of typing them, or do it only once.

You find them on the left under **What do you want to do?**: **Automations** on This PC, **Automate this folder** in a folder. Each one has a **Stop** and a **Start** button.

![The page Automations with three of them. Each has a line that says what it does and when, and a Stop or a Start button.](pictures/automations.png)

They run while Speed Files is open, and catch up when you open it again. Files that are still open or being downloaded wait. A move gives a file a number if its name is taken. A copy takes only what is new or newer, and the older one in the other folder goes to the recycle bin; on a drive without one it is gone. Deleting always means the recycle bin, so on a drive without one it is refused. Undo takes back what they did.

The sentences are understood on your PC, by a list of words. There is no AI in it, and nothing is sent anywhere.

### Photos and PDFs

Right-click photos and choose **Turn them into** to make JPG, PNG or a PDF of them, one or many at once. The old ones stay. HEIC and WebP need Microsoft's free extensions.

Right-click a PDF and choose **Turn, take out or sign pages**. There you can also make each page its own file. You sign it with your mouse or pen. Pick several PDFs and choose **Join** to make one of them. The PDF itself is never changed: what you make is a new file next to it.

### Too big for an email

Right-click photos, videos, songs or PDFs and choose **Make it fit**. Say how big they may be, all together: from 500 KB for strict forms to 14 MB for an email and 100 MB for chats. Speed Files tells you first what will come of it, and says so if it cannot work. In a PDF only the photos can get smaller. You get new files, and the old ones stay.

### Cut a piece out of a video

Right-click a video and choose **Cut a piece out**. Pull at the two ends under the picture, and save. There are two ways:

- **Without loss** takes the pictures along as they are. Such a piece can only start at some of the pictures, so it may start a little earlier. Speed Files says how much.
- **Exactly there** starts and ends just where you say. For that the pictures are written anew, which takes longer.

You can also save only its sound as MP3. For a whole video or a song in another format, choose **Turn it into**, then **MP3**. All of this happens on your PC, and what you make is always a new file. Speed Files reads the videos that Windows can read.

### Older versions of a document

Right-click a document and choose **Older versions**. Turn it on there once, and from then on a copy is kept each time you save. You can look at how it was, open a copy, save it as a new file, or go back to it. How it was until then is kept too.

![The page Versions of Story.txt. It lists how the document is now, and how it was earlier today and yesterday. The picked version can be read in the yellow frame on the right.](pictures/versions.png)

It is off until you turn it on, because every version needs as much room as the document. You choose how much they may take together: 2, 10 or 50 GB. When that is full, the oldest go first. If a document is deleted, its versions stay for 30 days.

It is for written documents, spreadsheets, slides, PDFs and notes up to 100 MB, in Desktop, Documents, Downloads, Pictures, Music, Videos and the folders you pinned. Files that are kept online and drives you pull out are left out. Speed Files looks for changes about every 30 seconds while it is open, so if you save twice within that time, only the last one is kept.

### Which is the best one?

Five photos of the same moment, or `Plan.docx`, `Plan v2.docx` and `Plan final.docx`: right-click beside your files and choose **Which is the best one?** Speed Files puts together what is nearly the same and shows the best one first, with a cup and the reason: sharper, better light, bigger, or it holds everything the others say.

![The page Which is the best one? shows four photos of the same forest. The first one has a cup and says Best: sharp, best light. Below the others it says Darker, Not as sharp and Smaller.](pictures/best-one.png)

**How it decides** and **Why this one?** show what was measured. **Pick the extra ones** only picks them. What goes is up to you, and a document that says something the best one does not is never picked.

It counts dots and compares words. It does not know who is in a photo, so it cannot see closed eyes or who smiles best. All of this happens on your PC, without AI, and nothing of it is written down. The first look at 6,300 photos took about three and a half minutes here.

### Lock with a password, and a vault

Right-click files or folders and choose **Lock with a password**. You get one locked file, and without the password nobody sees what is in it, not even the names. The ones without a lock stay, go to the recycle bin, or are deleted for good, as you choose.

A **vault** is a folder that needs a password. Right-click and choose **Put in the vault**, or drag things in, and they get locked. It locks itself after 10 minutes without you, and when you close Speed Files. If you open a file from it, your app gets a copy. If you change it, it goes back into the vault when that is locked.

Photos and PDFs show in an open vault like anywhere else. They are unlocked only in memory for that, and no small pictures of them are written to your drive.

**A forgotten password means the files are lost for good.** Nobody can open them then, not even we. Write it down and keep it somewhere safe. This is an alpha, so keep a second copy of what matters.

The encryption is the one that is built into Windows (AES with 256 bits). What you lock are ordinary 7z files, so the free app 7-Zip opens them with your password too, also without Speed Files.

### Send to my phone

Pick files, right-click and choose **Send to my phone**. Point the phone's camera at the square code, and the phone loads them over your Wi-Fi. It needs no app, and nothing goes through the internet. The phone gets only what you picked, and only while the window is open. It is not encrypted, so use it at home and not in a café.

### Your drives, and the room that is left

The first page shows how full each drive is, and how much room there is on all of them together. The bar turns red when a drive is nearly full.

To see what takes the most room, right-click a drive or a folder and choose **Biggest files**.

![The first page with six folders, four drives and the free space of each. 3.4 TB are free in all.](pictures/drives.png)

**What filled my drive?** shows what grew in the last days, and where. For that Speed Files notes once a day how big your big folders are, only on your PC. Until it has done so for a few days it goes by the dates of your files.

**Clean up** lists old temporary files, reports of programs that broke, what browsers keep of pages, the recycle bin, and what is left of programs that are gone. Only what you tick goes. What a program has open always stays. It is no registry cleaner: those free next to nothing and can break Windows.

### Two folders side by side

Move or copy from one to the other without losing your place. There are tabs too.

![Two folders next to each other in one window](pictures/side-by-side.png)

### Compare two folders

Pick two folders, right-click and choose **Compare these two**. You see what is only in one of them and what is newer. Then make one like the other, or give both everything. It says what it will do before it does it.

![Two folders with photos compared. 7 things are different, 14 files are the same. Buttons offer to make one like the other or to give both everything.](pictures/compare.png)

### It tells you why

When a copy or a search takes long, press **What takes so long?** Speed Files measures the reason while it works: very many small files, a slow drive, other apps that use the same drive, or Speed Files itself. If something would help, it says that too.

![A window that says Packing Field notes, with how many files are done, how fast it goes, how long it still takes, and why: they are very many small files.](pictures/why.png)

When something does not work, it says which file was in the way and which app has it open, and you can try again.

Press the free space at the bottom right to see **What Speed Files knows**: each drive, how much of it is known, and which folders Windows keeps closed.

### Tidy up

Right-click an empty spot in a folder to find **Files you have twice** and **Empty folders**. They are only shown. What goes is up to you.

**Colour labels** mark what belongs together. All things with the same colour are one click away, on the left.

### Strong or light, blue, green, red or dark

Blue sky is the one in most pictures here. The others are Green field, Red evening and Night, and each of the four also comes lighter: Light sky, Light field, Light evening and Dusk. Choose one under **Look**, or let it follow Windows: blue when Windows is light, night when it is dark. Contrast themes work as well.

**Night**

![A folder with photos on true black, with a dark blue panel](pictures/night.png)

**Red evening**, here as a list

![A folder as a list in red and white, with kind, date and size beside each name](pictures/evening.png)

**The lighter ones:** Light sky, Light field, Light evening and Dusk

![The same folder four times: with a pale blue, a pale green and a pale red top, and all in dark blue](pictures/lighter.png)

### And the rest

- **Everyday work.** Move, copy, rename, delete, and put things in a new folder. A long copy can be paused.
- **Fast copying.** Many small files are copied side by side.
- **Packed files.** Make zips, and open zip, 7z, rar, tar and cab like a folder. 7z and zip files with a password open too.
- **Folders from other apps.** If you want, they open in Speed Files too. It is off until you turn it on under **Look**.
- **Open a terminal here,** right in the folder you see.
- **As administrator.** For programs that need it. Windows asks you first, as always.
- **Other apps.** What programs such as 7-Zip add to the right-click menu of Windows is here too.
- **Sorting, both ways.** Choose Newest, A to Z, Biggest or Kind. Press the same one again to turn it round.
- **Addresses.** Copy one here or in another app, right-click the address and choose **Go to the copied address**.
- **Where you were.** Right-click **Back** or **Forward** to see the last 12 places.
- **Photos.** Crop, turn and flip JPG and PNG photos. What stays does not get worse. Make one the picture on your desktop, or print it.
- **Paste as a new file.** Copied words or a copied picture become a file.
- **Check a download.** See its number (SHA-256) and compare it with the one you copied.
- **Undo.** Moving, copying, renaming and deleting to the recycle bin can be taken back with `Ctrl Z`.

All files in these pictures are made up.

## What happens to your files

- A new file never takes the place of an old one by itself. If a name is taken, the new one gets a number. Older files are only replaced where you choose that, for example when you make two folders the same, set a rule for **When this is plugged in**, or start an automation that copies.
- Deleting puts things in the recycle bin. Some places have none, such as shared folders. There it asks you first, with names and sizes, because deleting is then for good.
- **Clean up** deletes old temporary files for good. Folders that programs left behind go to the recycle bin.
- A move to another drive copies and checks first. Only then does the old file go.
- What you lock is read back and compared before the one without a lock goes anywhere.

## What it keeps on your PC

Speed Files does not send anything over the internet. Only if you press **Ask VirusTotal**, your browser opens a page with the number of that file in its address, and **Second opinion** opens a page of ESET. **Send to my phone** stays in your own network. It keeps its own files in `%LOCALAPPDATA%\speed.exe`:

- a list of the names, sizes and dates of what is on your drives, so that it can find them at once. It never holds what is in your files
- names, places, sizes and dates of files that went away, for **Where did it go?** You can turn that off or make it forget everything, under **What this page remembers**
- from where to where you copied and moved things with it, for **Where is this from?** The same switch turns that off
- if you turned on **Older versions**, copies of your documents. These are the only ones here that hold what is in your files, and they can take a lot of room
- once a day the sizes of your big folders, for **What filled my drive?**
- your rules for folders and drives, and your automations
- a copy of every line that **Clean up** took out of the list of programs, so that it can be put back
- the lists of the last eight drives you pulled out, so that it still knows them when they come back
- your tabs, your chosen folders, kept searches, colour labels and your look
- `Speed Files crash.txt`, only if something went wrong

It changes a setting of Windows only if you choose **Open folders from other apps here**. Turn that off again before you delete or move Speed Files, or folders will open nowhere. Turning it off puts back what was there before.

If you turned on the safety net, turn it off before you delete Speed Files. That takes away the hidden `Speed Files net` folders on your drives. Otherwise they stay, and files you delete keep their room.

You can delete that folder at any time while the app is closed. All older versions of your documents go with it. Things you open out of a zip or a vault are put in `Speed Files opened` in your temp folder. Copies from a vault go away when it is locked, unless another app still has them open.

Passwords are never written down anywhere. Speed Files forgets them when it locks or closes. **Where did it go?** may still show the names of files from before you locked them.

## Keys

| Keys | What they do |
| --- | --- |
| Just type | Find |
| `Up` `Down` `Enter` | Choose and open |
| `Ctrl F` | Go to the find field |
| `Ctrl L` | Type or paste an address |
| `Alt Left` `Alt Right` `Alt Up` | Back, forward, one folder up |
| `Space` | Show it big, and back to the list |
| `Ctrl Space` | Pick more than one |
| `Alt Page Up` `Alt Page Down` | Scroll the preview |
| `Ctrl C` `Ctrl X` `Ctrl V` | Copy, cut, paste |
| `F2` `Delete` | Rename, delete |
| `Ctrl Z` `Ctrl Y` | Undo, do again |
| `Ctrl T` `Ctrl W` `Ctrl Tab` | New tab, close it, next one |
| `Ctrl 1` to `Ctrl 9` | Go to that tab |
| `Ctrl Shift T` | Open the closed tab again |
| `Ctrl N` `Ctrl Shift N` | New window, new folder |
| `Ctrl H` `F11` | Show hidden things, use the whole screen |
| `Ctrl` and the wheel | Bigger or smaller |
| `Ctrl R` `Ctrl Shift R` | Turn a photo right or left |
| `Ctrl P` | Print |
| `Left` `Right` | While cutting a video: one second back or forward. With `Shift` a tenth, with `Ctrl` ten seconds |
| `S` `E` | While cutting a video: start here, end here |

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
- **Look further back** with the administrator's yes, and drives that are really pulled out
- a rule for **When this is plugged in** with a real USB drive
- automations over days, in a real Downloads folder, and with a USB drive. We tried them with files we made ourselves
- **Send to my phone** with a real phone. We only fetched the files on the PC itself
- videos straight from a phone, and HEVC, MKV, AVI and WMV videos. We cut and shrank only videos we made ourselves
- **Older versions** with real Word and Excel files, over many days, and with OneDrive. We tried it with files we made ourselves
- **Which is the best one?** with somebody's real photos and documents, looked at one by one. We tried it with files we made ourselves. On a real PC we only measured how long it takes
- **What happened here?** on somebody's own folders, looked at line by line, and on drives in a network. We tried it with files we made ourselves. On a real PC we only measured how long it takes
- very big vaults, vaults on a USB drive or in OneDrive, and changing a document from a vault in a real app such as Word. We changed it with a small program
- HEIC and WebP photos, with Microsoft's extensions for them
- **Clean up** where Windows asks for permission, and emptying the recycle bin with it
- the virus check with Windows Defender, and with a real virus. With ESET NOD32 it found the harmless test file
- printing, and making a photo the desktop picture
- a very fast screen, such as 144 Hz
- running next to a real game
- rar files that are really squeezed: we have no program that makes them
- opening folders from other apps, on a real PC
- the screen reader, by ear
- the reasons for slow work when it is a USB drive, a phone, another PC or another app

**It cannot do this yet:** open rar files that have a password, look for words in documents that have one, open 7z files made with PPMd, show videos or texts inside a vault before you open them, and rename or move things in it.

If you try one of these, we would love to hear how it went.

## Build it yourself

You need [Rust](https://rustup.rs) and nothing else. The app uses no outside packages.

```
rustup toolchain install 1.101.0-x86_64-pc-windows-gnu
cd app
cargo +1.101.0-x86_64-pc-windows-gnu build --release -p speed-files
```

The app is then in `app/target/release/speed-files.exe`. `cargo test --workspace` runs the tests. They only change files they made themselves, in your temp folder, and a few of those pass through your recycle bin. One test uses a key of its own in the registry and removes it again.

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
