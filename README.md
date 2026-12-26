<p align="center">
  <a href="https://github.com/lacodda/kilna-plugin-youtube/actions"><img src="https://img.shields.io/github/actions/workflow/status/lacodda/kilna-plugin-youtube/ci.yml?style=flat-square" alt="CI"></a>
  <a href="https://github.com/lacodda/kilna-plugin-youtube/releases"><img src="https://img.shields.io/github/v/release/lacodda/kilna-plugin-youtube?style=flat-square" alt="Release"></a>
  <a href="https://github.com/lacodda/kilna-plugin-youtube/blob/main/LICENSE"><img src="https://img.shields.io/github/license/lacodda/kilna-plugin-youtube?style=flat-square" alt="License"></a>
</p>

> Puts [kilna](https://github.com/lacodda/kilna) releases out on YouTube: the video with its title, description and tags, booked for its moment, with its cover and its playlists - and the link handed back to kilna.

kilna plans what goes out where and when. A door of its profile - a channel's videos, its shorts - can name the plugin a release goes out through; this plugin is kilna's way to YouTube. On a release that is ready, **Put out on YouTube…** sends the video through your own Google Cloud project, and kilna records the link it gets back as one edit, with one undo.

[Русская версия](docs/ru/README.md)

## Install

Windows (PowerShell):

```powershell
irm https://raw.githubusercontent.com/lacodda/kilna-plugin-youtube/main/tools/install.ps1 | iex
```

macOS and Linux:

```sh
curl -fsSL https://raw.githubusercontent.com/lacodda/kilna-plugin-youtube/main/tools/install.sh | sh
```

The installer puts the plugin in kilna's `plugins` folder. It needs kilna v0.257 or later: its OAuth client and its yt-dlp are files chosen in the system's dialog, a kind of setting an older kilna cannot read. Plugin v0.7.0 is the last for an older kilna. `KILNA_PLUGIN_YOUTUBE_VERSION` pins a release, `KILNA_PLUGIN_YOUTUBE_DIR` another folder.

## Your Google Cloud project

YouTube lets a program upload only through an OAuth client of a Google Cloud project, and counts what it does against that project's quota. The plugin brings no project of its own: you make one, once, and every channel you have signs in through it.

1. In the [Google Cloud console](https://console.cloud.google.com/), create a project and enable **YouTube Data API v3** for it - and **YouTube Analytics API**, for the watch time and subscribers of [numbers](#numbers).
2. Under **Google Auth Platform**, set up the consent screen: external, your own address as the support and developer contact, and under **Audience** add the Google accounts of your channels as test users.
3. Under **Clients**, create a client of the type **Desktop app**, and download its JSON - `client_secret_….json`.
4. In kilna, **Settings → Plugins → YouTube**: set **OAuth client file** to that file. Once is enough: the plugin keeps a copy on this machine, and every space uses it.

While the consent screen is in testing, Google ends a sign-in after seven days. Publishing the app (**Audience → Publish app**) keeps a sign-in until you withdraw it; for your own channels Google does not need to verify it, and shows a warning on the consent page you can pass.

## Using it

1. **Sign in.** In **Settings → Plugins → YouTube**, **Sign in to YouTube…** opens your browser on Google's account chooser. Choose the channel's account - or its brand account - and allow. Each kilna space signs in on its own, so every space can be a channel of its own; **Check** says which channel a space is signed in to, for one unit of quota.
2. **Name the door.** In **Settings → Profile**, under the door a channel's videos go out at, set **Goes out through** to YouTube.
3. **Put it out.** On a release at that door, **Put out on YouTube…** shows what goes - the file, the moment, the cover - and sends it when you say so.

What happens then:

- **First, one unit:** the channel the space is signed in to. A day whose quota is spent stops here, before anything is sent; so does a day that could not pay for the whole run.
- **Then the channel is looked through for the release's title.** A video already there - put up by hand, say - is linked to the release, and nothing is sent. Two videos under the same title are left for you to link by hand.
- **The video is sent** with the release's title, description and tags, in YouTube's Music category, declared made for no children, with no paid promotion and - unless a setting says otherwise - as altered or synthetic content. A moment ahead of now is booked: the video stays private until then. A moment already gone, or a release with no day, goes public at once.
- **The cover is put on.** A short's cover only once YouTube has processed the short: set any sooner, Shorts show a frame of the video instead. When YouTube takes longer than five minutes, the cover waits; putting the release out again later puts on only the cover.
- **The video is added to the playlists the release stands in.** kilna hands them over as it keeps them (v0.253): each is found by its page, else by its name as a viewer reads it - `Deep Work` finds `🖤 Deep Work` - and one read newest first takes the video at its top. Missing ones are made when the setting says so, with the text kilna keeps of them, and named otherwise; kilna keeps the page of each. An older kilna names them in the release's field, with commas between.
- **kilna records the link.** A video that went public is out on its day; one booked for later keeps its link, and kilna marks it out when its moment comes. What the plugin did - the video, the cover it wears, the playlists, the declarations YouTube never says back - is kept on the release, so the next run knows.

An upload cut short - kilna closed, Stop pressed, the connection lost - is taken up where it broke off on the next run, and a video sent whose link did not reach kilna is linked, never sent twice.

**A month in one go** (kilna v0.226). The calendar's menu has **Put out the month on YouTube…**: the releases of the month on screen still to go, one after another, each recorded as soon as it is on the channel.

**When the quota is spent, or the sign-in withdrawn,** the plugin says so - with the time the quota turns on your computer's clock - and kilna offers to put the release, or the rest of the month, out by hand: its file, cover and words to carry over to YouTube Studio, and the link you bring back kept.

**Links read back.** **Find links on YouTube…** - in the calendar's menu and in Settings → Plugins - reads the channel once and matches its videos to the space's releases that have no link yet: by title, with the channel's name in front and every mark left out; the day only tells two of one title apart. A private video with no time to go public is left until it is booked. kilna shows what was found, and keeps only what you leave ticked.

## Numbers

**Refresh numbers from YouTube…** (kilna v0.227) - on a release that is out with its link, and for every such release of the space in **Settings → Plugins** - reads how the videos did, by the video each release's own link names:

- **views, likes and comments** - what everyone sees - from YouTube Data API, 1 unit for every 50 videos;
- **watch time, the average view, how much of it was watched, and subscribers gained** - what only the channel's owner sees - from YouTube Analytics API, over each video's whole life. It keeps a quota of its own; when it is not enabled in your Cloud project, the answer says so and the rest is read all the same.

A count YouTube does not say - likes the channel hides - is left out, never sent as nought. kilna keeps what was read at once, beside the earlier readings, and one undo takes it back.

**When the Data API refuses** - the day's quota is spent, the space is not signed in - views, likes and comments are read from each video's page by [yt-dlp](https://github.com/yt-dlp/yt-dlp), when it is installed: a few seconds a video, and no quota. Watch time and subscribers need the API.

## Comments

**Read from YouTube…** (kilna v0.228) - on kilna's Comments screen, and in **Settings → Plugins** - reads what the audience wrote under the channel's videos, newest first, back to the day the last read stopped: 1 unit for every 100 threads. The first read goes through the whole channel. Threads that still wait for an answer in kilna are looked at again, 1 unit for every 50, so an answer the channel gave on YouTube meanwhile comes back too; a thread with more replies than YouTube hands at once has the rest read, 1 unit, when the channel's answer may be among them. The channel's own comments are not handed over. kilna keeps what was read at once, each comment under the release its video is and under the channel's name, and one undo takes it back.

**Post on YouTube**, on a comment read so, puts the answer written in kilna up under it as the channel: 50 units. Nothing is posted otherwise.

**When the Data API refuses**, the comments under the space's videos are read from their pages by yt-dlp, with their days as near as a page says them ("3 weeks ago"). Such a day is marked as the page's reckoning, so kilna keeps the day a comment pasted in before already has.

## Pinned comments

**Pinned comments on YouTube…** (kilna v0.229) - in the calendar's menu, and in **Settings → Plugins** - puts each release's pinned comment up under its video, as the channel's own comment. Its words are the release's `pinned` field. It looks first, and writes nothing: a release whose pinned comment the plugin put up before, as its words now say, is passed over at no cost; the rest are looked for under their videos, 1 unit each, and come back as **to post** - the channel has no comment there - **to change** - it has one, which says something else - or **up already**. You tick which go: 50 units each. A changed comment keeps its place and its pin. YouTube lets no program pin a comment, so a new one is pinned by hand: kilna links to each, and its menu there has **Pin**.

A video that is not public yet takes no comment, and waits for a later run. One with several of the channel's comments under it is left for you to change in Studio: YouTube does not say which of them is pinned. A pinned comment taken down on YouTube since the plugin put it up goes up anew.

## Who can see a video

**Check what is open on YouTube…** (kilna v0.249) - in the calendar's menu, in **Settings → Plugins**, and for one release under **Availability…** - asks YouTube how the videos of the space's releases stand: open to everyone, seen by link, private, or not there any more. kilna keeps what changed since it last knew. It costs 1 unit for every 50 videos, and [numbers](#numbers) bring the same with them at no cost of their own.

A video is called deleted only for sure: the plugin put it on this channel itself, or YouTube's public card of it answers "not found". One that may be private on another channel is left out, and said so. A private video booked to go public, and one YouTube turned down, come with the reason.

**Closing or opening.** On a release's **Availability…**, choose how it should stand and leave **Change it on YouTube now** ticked: the video becomes public, unlisted or private, 51 units. Its license, embedding, public statistics and audience go back as they stood, and the AI declaration as the release keeps it, else as the setting says: YouTube takes that one and never says it back. kilna keeps how the video stands after, as YouTube answers.

**The plugin deletes no video.** kilna does not ask for it, and there is no such command: a deletion cannot be taken back. Delete in YouTube Studio; the next check finds it gone.

## Playlists

**Read the channel's playlists** (kilna v0.253) - on kilna's Playlists screen - reads every playlist of the channel with what is in it: 1 unit for every 50 playlists, 1 for every 50 videos in each, and 1 for the channel's front page. Since 0.9 kilna (v1.24) is told which playlists the front page shows, so a seasonal one brought forward there is not asked for again. Each video is told by the link of the release it is; one no release links is handed over by its title. A playlist is the one of kilna's whose page it is, else the one of its name. kilna shows where the two differ, and you choose which side is right, a playlist at a time or all of them.

**Bringing the channel to what kilna keeps** makes the fewest changes that get it there, 50 units each: a playlist made, its name and text written, a video put in by its neighbour, taken out, moved. A playlist of two hundred turned round is moved video by video, so kilna says what it will cost before you press. When the day's quota runs out halfway, what was done is kept, the rest is named, and the next run goes on from there.

- **A video kilna does not know stays** in its playlist, where it stands.
- **No playlist is deleted,** and none is closed or opened.
- A playlist **YouTube sorts by itself** - by date, by popularity - is filled, but nothing in it is moved: YouTube refuses a place in it until its order is set to Manual in YouTube Studio.
- A video YouTube will not take is named with its reason, and the others go in without it.

## Quota

A Google Cloud project gets two allowances of YouTube Data API a day: 100 uploads, and 10 000 units for everything else. Both are shared by every channel signed in through it, and the day turns at midnight Pacific time. An upload takes one of the 100 and no units; a cover, a playlist entry or a new playlist takes 50 units each; a read 1. A video with its cover and one playlist comes to about 105 units, so a day holds some ninety of them. (An upload took 1 600 units before YouTube [counted it apart](https://developers.google.com/youtube/v3/determine_quota_cost), and the plugin before v0.10.0 stopped at the sixth.) Reading the channel for links costs 1 unit and 2 more for every 50 videos; reading comments, 1 unit for every 100; an answer, 50; looking for pinned comments, 1 a video, and putting one up or changing it, 50; asking who can see the videos, 1 for every 50, and opening or closing one, 51; reading the playlists, 1 for every 50 videos in each and 1 for the front page, and every change of one, 50. The plugin counts what every space spends on this machine, refuses a run the day can no longer finish - naming the allowance that ran out - and tells kilna what each run spent and what the day has left.

## Settings

In kilna: **Settings → Plugins → YouTube**.

| Key | Default | Meaning |
| --- | --- | --- |
| `client` | empty | The OAuth client file of your Google Cloud project, chosen with **Choose…**. Kept as a copy for every space of this machine: a space with this empty uses the client set last. |
| `daily_quota` | `10000` | The project's units a day, when Google raised them. |
| `daily_uploads` | `100` | The project's uploads a day, when Google raised them. |
| `synthetic` | on | Declare every video as altered or synthetic content. |
| `make_playlists` | off | When a release is put out, make a playlist it stands in and the channel does not have, public. |
| `category` | `10` | YouTube's category for every upload; 10 is Music. |
| `yt_dlp` | `yt-dlp` | The yt-dlp that reads the numbers and the comments from each video's page when the API refuses: its path, chosen with **Choose…**, or its name on PATH, written by hand. |
| `title_field`, `description_field`, `tags_field`, `playlists_field`, `pinned_field` | `title`, `description`, `tags`, `playlists`, `pinned` | The release fields - or keys of its meta - the words are read from. |

## Where it keeps what

kilna hands the plugin two folders of its own on this machine, outside the space, which is copied and moved: `plugin-data/kilna-plugin-youtube/` for the day's quota and the OAuth client (`client.json`), and `…/spaces/<space>/` for a space's sign-in (`token.json`) and the uploads it has under way (`uploads.json`). Signing a space out is deleting its `token.json`.

## Status

The plugin is built and tested on Windows, macOS and Linux against a scripted YouTube: a booked upload with its cover and playlists, a video already on the channel, twins, a spent day and a day that cannot pay, a short's cover waiting, a second run sending only what is left, an upload taken up after a break, a dropped connection, links matched by title and told apart by day, numbers read through both APIs, through the pages when the quota is spent, and without the analytics when they are off, and comments read back to a day, looked at again while they wait, read from the pages when the API refuses, and answered, and pinned comments looked for, put up, changed in place, put up anew when taken down there, and stopped by a spent day with what went up kept, and videos found open, by link, private, turned down, deleted or hidden, closed with the rest of their status kept, and left alone on another channel, and playlists read with what is in them, made, rewritten, filled, thinned and put in order in the fewest changes, taken up after a spent day, and filled when YouTube sorts them itself. It has not yet been run against a real channel.

## The protocol

A kilna plugin is an executable run once per call: `--manifest` prints what it offers, `run` reads one invocation on stdin and prints one outcome on stdout. A publishing plugin names its platform in the manifest - `"publish": { "service": "YouTube", "offers": ["sign_in", "check", "links", "numbers", "comments", "reply", "pins", "availability", "set_availability", "playlists", "set_playlists"] }` - and kilna asks it `publish` and what it offers with `"target": "publish"`, handing it the release as kilna's outgoing step and two folders of its own. See [Writing a plugin](https://lacodda.github.io/kilna/guides/writing-a-plugin/).

## License

MIT
