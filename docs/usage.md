# Using Funkbild Sync

[Install](../README.md#install) · [Connect](#connect-to-funkbild) · [Upload](#choose-recording-folders) · [Activity](#follow-your-transfers) · [Library](#library) · [Recover a clip](#recover-a-missing-copy) · [Troubleshooting](#troubleshooting)

## Connect to Funkbild

1. Enter your server's public address, such as `clips.example.org`. Sync connects over HTTPS. For a server on this computer, type the full address, such as `http://localhost:2552`.
2. Click **Sign in with Library**. Approve both reading clips and uploading private drafts in your browser. You can browse immediately, even without a recording or download folder.
3. Click your profile picture or initials in the top right to check storage, manage automatic sync, change appearance, or sign out. **Open web app in browser** opens the Funkbild instance shown under it. You can revoke access in the web app's security settings.

<img src="images/account.png" width="720" alt="The account menu shows storage usage, the web app at funkbild.example and the Automatic sync switch." />

Sync requests exactly `clips:read` and `clips:upload_draft`. If you deselect either permission, sign-in stops. Automatic downloads stay off until you choose **Keep originals**.

Sync signs in with PKCE and stores its token in Windows Credential Manager, the macOS Keychain, or your Linux Secret Service keyring. It verifies the exact permissions on sign-in and on every session restore, and never asks to publish or delete clips.

### If you used Alloy Sync

Funkbild Sync is a separate app. It doesn't read Alloy Sync's folders, upload history, or saved sign-in, and it can't connect to an Alloy server. Quit and uninstall Alloy Sync, then set up your folders again here.

## Choose recording folders

1. Open Folders and choose a recording directory. Use Add folder to track more directories. Recording roots cannot overlap.
2. Turn on the folders you want to upload. New folders start off, and each Upload switch covers new MP4s directly inside that folder. Enabling `ShadowPlay/Apex Legends` leaves `ShadowPlay/Desktop` alone.
3. Click Choose game to search Funkbild and SteamGridDB. Picking a SteamGridDB result adds it to the server's catalogue. Changing the game only applies to future uploads, leaving existing clips and filenames alone.
4. Open the account menu in the top right and turn on **Automatic sync**. The switch appears once a folder is ready to sync. Sync scans every 10 seconds, skipping dotfiles, symlinks, and empty files, and queues a recording once its size and modification time stay unchanged across two scans.

Recordings that were already in a folder when you turned it on stay where they are. To send them, open the folder and click Upload next to one or Upload all above the list. This works for folders that are off and while sync is paused. Sync sends the newest recordings first, so what you just recorded doesn't wait behind older footage.

Uploads arrive as private drafts visible only to you and your instance admins. Change visibility in Funkbild when you want to share one.

**Pause** next to a recording folder stops automatic uploads for that folder and its subfolders. To pause automatic uploads and downloads across the whole app, turn off **Automatic sync** in the account menu or click pause in the tray. You can still upload, download, restore and re-upload individual clips while paused.

To stop tracking a recording folder, click Remove and confirm. That clears its folder settings while leaving your recordings, uploaded clips, and upload history intact.

## Follow your transfers

During an upload or download, progress appears at the bottom of the window. Activity lists every recording Sync has moved, will move, or couldn't move. Search by name, clip title, or folder, or filter to what's in progress, failed, or done. Click a recording to play it, or click its status to open the clip on Funkbild.

| Status | What you can do |
| --- | --- |
| Uploading | Stop cancels the upload once the current part finishes. Parts Funkbild already has are kept, so a later Upload resumes from there. |
| Queued | Skip keeps the recording off Funkbild. If a connection problem holds it up, the row says so and Sync tries again after a minute. |
| Failed | The row gives the reason. Retry tries again now, and Sync retries on its own about every 15 minutes. Skip gives up on the recording. |
| Skipped | Upload sends it after all. |

When something fails, the header notes it next to Activity. The tray and narrow windows show a Review button that opens the list.

Copy link appears next to published and unlisted clips here, in Library, and in the tray. Private drafts don't have it because their links only work for you.

## Library

Open **Library** and search by title or game. **All clips** includes private drafts and clips from other devices. **Local originals** shows clips Sync can match to files on this computer. **Missing** lists previously paired originals you can restore.

If you're still signed in with an older upload-only session, Library shows the last 20 clips synced on this computer. Choose [**Sign in with Library**](images/connect-library.png) and approve both permissions for the same account. Cancelling leaves your current access in place.

Click a video in the grid to play the current cut in Sync. No folder is required. Playback streams the clip without saving it. Use the timeline to seek, Space to pause or resume, and the arrow keys to skip five seconds. **Back to clips** returns to the same search, filter and page. Escape closes the expanded view first, then returns to the grid.

Choose **Edit in Funkbild** to change the trim in your browser. The editor uses your browser account, so you may need to sign in there. Sync never asks for edit permissions.

<img src="images/library.png" width="900" alt="Library grid with game names, durations and a search field." />

### Save a clip

Choose **Download** on a ready MP4. **Save original** includes all the footage, even parts trimmed out of the clip. When a clip is trimmed, **Save cut** saves the current edit as a separate file. Later edits leave that file alone. Saving a cut doesn't count as having the original.

The first time you save a file, choose a writable destination outside all recording folders. Under **Folders**, click the download folder to browse saved files or **Manage downloads** to change the destination. Earlier downloads stay in place. Sync never overwrites an existing file.

### Keep originals automatically

In **Folders → Manage downloads**, choose a destination. To save files only when you request them, leave **Only clips I choose** selected and click **Save folder**.

For automatic downloads, select **Keep originals**. Review the number of originals and their total size, then click **Keep originals** to confirm. Back and Cancel discard unsaved changes. If sync is paused, turn on **Automatic sync** in the account menu.

Sync downloads all ready MP4 originals this computer has never synced, including private drafts, then picks up new ones. Previously removed originals stay missing until you restore them. If you used two-way sync before upgrading, Sync keeps your existing download folder and automatic downloads.

To stop, select **Only clips I choose** and click **Stop automatic downloads**. Your saved files stay in place and Library stays connected. Signing out disconnects Library on this device.

## Browse recordings

- Click a folder name or clip count to browse subfolders and recordings, newest first, 20 recordings per page. Click a folder in the breadcrumb trail to go back up. Browsing works for paused folders and folders with uploads off.
- Click a recording to play the local file in Sync. **Open file** uses your default player, **Open folder** launches your file manager, and clicking a clip’s sharing status opens Funkbild in your browser.
- The tray shows the latest three clips synced on this device that are still available on Funkbild. Library and the tray sort by publication date, or creation date for unpublished clips. Downloading or restoring a clip keeps that date. After a week, Sync switches to the calendar date in your time zone.

Sync matches files by path, size, and modification time. Edits on Funkbild never rename local files or change folder links. Sync checks for updated titles, games, visibility, and processing status when you open a view, then every 10 seconds while processing and every five minutes after that.

## Recover a missing copy

Deleting a file or clip leaves the other copy alone. Sync remembers paired clips across restarts, so a missing copy stays missing until you ask for a one-time transfer.

| What remains | What you can do |
| --- | --- |
| Both copies | Play the local file or open the clip on Funkbild. |
| On Funkbild only | Open **Library → Missing** and click **Restore**. For a trimmed clip, open **Download** and choose **Restore** for the original. |
| On this device only | Look for No longer on Funkbild. Click Re-upload in the recording or download folder. Sync checks again and creates a private draft if the clip is still unavailable. |
| Neither copy | The clip disappears from Library and the tray. |

No longer on Funkbild means someone deleted the clip or your account lost access. Network errors keep the last known status. A recording with an Upload button has no previous upload, and nothing will send it on its own.

## Tray and appearance

Closing the main window keeps Sync running in the tray, or in the menu bar on macOS. On Linux this requires a tray host. Click the icon or use its context menu for compact controls. Click **Close**, press `Escape` or click the icon again to dismiss the popup. Use **Open Funkbild Sync** to bring up the main window. On macOS the Dock icon shows only while the main window is open.

Sync follows the desktop theme by default. Open the account menu and pick System, Light, or Dark under **Appearance** for both windows.

## Troubleshooting

### Sync asks me to sign in again

If Funkbild stops accepting a saved session, Sync pauses transfers. Click **Sign in with Library** in the bottom bar or tray. Use the same account and turn **Automatic sync** back on after approval. Temporary network errors retry on their own.

### A transfer stopped

The tray shows the transfer phase and byte count; open the full window for a time estimate. If Funkbild asks Sync to slow down, Sync waits for the server's retry interval.

Uploads run one at a time. On retry, Sync asks Funkbild which parts arrived and sends only the missing ones. A SHA-256 hash lets Funkbild recognize the same recording on your account even after a rename, though a clip uploaded without that key can still produce a duplicate.

Downloads alternate with uploads. A connected Library checks for changes on startup and about every 30 seconds, even while transfers are paused. Sync refreshes the full list every 30 minutes. An interrupted download resumes if the server confirms the same strong ETag. Sync checks the file type and size before moving the temporary file into place.

### A recording won't fit

Funkbild reserves space for new uploads and checks quota again when finalizing. Free space in Funkbild or ask your admin to raise the limit. Other recordings can still sync. Automatic uploads retry about every 15 minutes while sync is running, or right away if you click Retry in Activity. For a failed manual re-upload, click Re-upload again.

Downloads also need free space on your machine. Sync leaves at least 100 MiB free when planning each download.

### A preview is dark or a clip won’t play

Sync looks for a clear frame near the end of the recording, then checks the beginning. It can brighten shadows for local thumbnails without touching the video, and it skips nearly black frames when making a small JPEG for Funkbild's upload queue.

If the system video decoder cannot play a clip, choose **Watch in browser** in Library or **Open file** for a local recording. On Linux, Sync uses GStreamer and its codec plugins. The Nix package includes them.

On servers that defer encoding, Funkbild's editor plays the original until you trim or share the clip. Until then your browser needs to support the original codec. See [Funkbild's recording guide](https://github.com/elster-works/funkbild/blob/main/docs/recording.md) for capture settings and audio tracks.

### Desktop integration or uninstallation

- **Linux.** Needs a StatusNotifierItem tray host, an XDG file picker portal, and an unlocked Secret Service keyring. Some Wayland panels look up `app.funkbild.Sync.desktop` for the name and icon. Run `nix profile add github:elster-works/funkbild-sync` to put the launcher and its Start in tray action on your desktop search path.
- **macOS.** Asks for access the first time Sync reads a recording folder in a protected location such as Desktop, Documents, Downloads, or a removable drive. If you declined, turn it on under System Settings -> Privacy & Security -> Files & Folders.
- **Windows.** Quit from the tray before upgrading or uninstalling. Removing Sync from Windows Settings leaves recordings, history, and preferences behind. Sign out first if you want to remove the saved credentials.

Sync saves folder settings, clip IDs, upload checkpoints, and metadata in `library.json` inside your local app data directory. Because it contains local filenames and server details, don't attach it to public issues.
