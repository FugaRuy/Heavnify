// The steps of the setup guide and which of them are done, kept free of the
// DOM and of imports so they are testable on their own
// (tests/settings_guide.test.mjs, run with `node --test`).

export type Player = "spotify" | "pear" | "ytmdesktop" | "limusic" | "aeri" | "spotifast" | "riff";
export const PLAYER_NAMES: Record<Player, string> = {
  spotify: "Spotify", pear: "Pear Desktop", ytmdesktop: "YouTube Music Desktop App", limusic: "LiMusic", aeri: "Aeri", spotifast: "Spotifast", riff: "Riff",
};
export type Step = {
  title: string;
  text: string;
  done: boolean;
  /** A download page that belongs to the step. */
  link?: { text: string; url: string };
};
export type GuideState = {
  /** Spotify is connected through Spicetify. */
  spotify: boolean;
  /** extras.ytmusic.status: off | searching | locked | waiting | denied | connected */
  ytmusic: string;
  /** The app that status is about: "" | pear | ytmdesktop | aeri */
  app: string;
  /** What ytmdesktop shows while it asks. */
  code: string;
  /** Uri of the song Statusify is following, or "". */
  uri: string;
  linux: boolean;
  /** extras.riff: off | searching | connected */
  riff: string;
  /** extras.mpris.name: the player read without Spicetify, or "". */
  reader: string;
};

export const PEAR_URL = "https://github.com/pear-devs/pear-desktop/releases/latest";
export const YTMD_URL = "https://github.com/ytmdesktop/ytmdesktop/releases/latest";
export const SPOTIFY_URL = "https://www.spotify.com/download/";
export const SPICETIFY_URL = "https://spicetify.app/";

export const LIMUSIC_URL = "https://github.com/simohypers/limusic/releases/latest";
export const AERI_URL = "https://github.com/grapedjuice/aeri/releases/latest";

/** extras.mpris.name of LiMusic (Windows: limusic-native, Linux: limusic). */
export const isLiMusic = (reader: string) => reader.includes("limusic");
/** extras.mpris.name of Aeri (Windows: ytm-rs, Linux: ytm_rs). */
export const isAeri = (reader: string) => /^(ytm[-_]rs|aeri)/.test(reader);

/** The YouTube Music app Statusify follows now, by name, or "". */
export function ytConnectedApp(s: Pick<GuideState, "ytmusic" | "app" | "reader">): string {
  if (s.ytmusic === "connected") return PLAYER_NAMES[s.app as Player] ?? "";
  if (isLiMusic(s.reader)) return "LiMusic";
  if (isAeri(s.reader)) return "Aeri";
  return "";
}

export const RIFF_URL = "https://github.com/rootscripts/riff/releases/latest";
export const SPOTIFAST_URL = "https://spotifast.rocks/download/";

export const isYtMusic = (uri: string) => uri.startsWith("ytmusic:");

/** A later step that is done means the ones before it are too. */
function settle(steps: Step[]): Step[] {
  let last = -1;
  steps.forEach((s, i) => s.done && (last = i));
  return steps.map((s, i) => ({ ...s, done: i <= last }));
}

export function guideSteps(player: Player, s: GuideState): Step[] {
  if (player === "ytmdesktop") {
    const mine = s.app === "ytmdesktop" ? s.ytmusic : "";
    const answered = mine === "connected";
    const open = answered || mine === "waiting" || mine === "denied";
    return settle([
      {
        title: "Install YouTube Music Desktop App and open it",
        text: "A free app made by the community. YouTube Music in a browser doesn't work.",
        done: open || mine === "locked",
        link: { text: "Download it ↗", url: YTMD_URL },
      },
      { title: "Turn on its Companion server", text: "In that app: Settings (the gear at the top), Integrations, Companion server.", done: open || mine === "locked" },
      { title: "Turn on Enable companion authorization", text: "It's right under the Companion server switch. Then wait a few seconds.", done: open },
      {
        title: "Press Allow",
        text: mine === "waiting" && s.code ? `The app asks about Statusify and shows the code ${s.code}. You have 30 seconds.` : "The app asks whether Statusify may connect. You have 30 seconds.",
        done: answered,
      },
      { title: "Play a song", text: "Your status appears on Discord by itself.", done: answered && isYtMusic(s.uri) },
    ]);
  }
  if (player === "pear") {
    const mine = s.app === "pear" ? s.ytmusic : "";
    const answered = mine === "connected";
    const found = answered || mine === "waiting" || mine === "denied";
    return settle([
      {
        title: "Install Pear Desktop and open it",
        text: "YouTube Music has no desktop app of its own. Pear Desktop is a free one, made by the community. YouTube Music in a browser doesn't work.",
        done: found,
        link: { text: "Download Pear Desktop ↗", url: PEAR_URL },
      },
      { title: "Turn on its API Server", text: "In Pear Desktop's menu, click Plugins, then API Server.", done: found },
      { title: "Press Allow", text: "Pear Desktop asks whether Statusify may connect.", done: answered },
      { title: "Play a song", text: "Your status appears on Discord by itself.", done: answered && isYtMusic(s.uri) },
    ]);
  }
  if (player === "limusic") {
    const found = isLiMusic(s.reader);
    return settle([
      {
        title: "Install LiMusic and open it",
        text: "A free YouTube Music app made by the community. Statusify reads it through the system's media controls, so there is nothing to allow.",
        done: found,
        link: { text: "Download LiMusic ↗", url: LIMUSIC_URL },
      },
      { title: "Turn off LiMusic's own Discord status", text: "Click the Discord mark in LiMusic until its dot is no longer green. Otherwise it shows a status of its own next to this one.", done: false },
      { title: "Play a song", text: "Your status appears on Discord by itself, with the lyrics from LRCLIB.", done: found && s.uri !== "" },
    ]);
  }
  if (player === "aeri") {
    const remote = s.app === "aeri" && s.ytmusic === "connected";
    const found = remote || isAeri(s.reader);
    return settle([
      {
        title: "Install Aeri and open it",
        text: "A free YouTube Music app made by the community. Statusify finds it by itself through the system's media controls.",
        done: found,
        link: { text: "Download Aeri ↗", url: AERI_URL },
      },
      {
        title: "Turn on Stream Deck in Aeri (optional)",
        text: "In Aeri: Settings, Connections, Stream Deck. Then pause, skip, likes and the volume work from Statusify too, and the song links to YouTube Music.",
        done: remote,
      },
      { title: "Turn off Aeri's own Discord status", text: "In Aeri's settings, turn off showing the song on your Discord profile. Otherwise it shows a status of its own next to this one.", done: false },
      { title: "Play a song", text: "Your status appears on Discord by itself, with the lyrics from LRCLIB.", done: found && s.uri !== "" },
    ]);
  }
  if (player === "riff") {
    const found = s.riff === "connected";
    return settle([
      {
        title: "Install Riff and open it",
        text: `A free app made by the community. You need version 0.8.2 or newer: ${s.linux ? "the file that ends in .AppImage" : "the file that ends in .exe"}.`,
        done: found,
        link: { text: "Download Riff ↗", url: RIFF_URL },
      },
      { title: "Turn off Discord RPC in Riff's settings", text: "Otherwise Riff shows a status of its own next to this one.", done: false },
      { title: "Play a song", text: "Your status appears on Discord by itself. Pause and skip in Riff.", done: found && (isYtMusic(s.uri) || s.uri.startsWith("riff:")) },
    ]);
  }
  if (player === "spotifast") {
    return settle([
      {
        title: "Install Spotifast and log in",
        text: "A free app made by the community. It only plays music with Spotify Premium, and shows you how to connect your account.",
        done: false,
        link: { text: "Download Spotifast ↗", url: SPOTIFAST_URL },
      },
      { title: "Close the normal Spotify app", text: "While it's open and set up with Statusify, your status follows that one.", done: false },
      { title: "Play a song", text: "Your status appears on Discord by itself. You don't need Spicetify.", done: s.reader.startsWith("spotifast") && s.uri !== "" },
    ]);
  }
  const steps: Step[] = [
    {
      title: "Install Spotify and log in",
      text: s.linux ? "You need the desktop app, not the web player." : "You need the desktop app from spotify.com, not the one from the Microsoft Store.",
      done: false,
      link: { text: "Download Spotify ↗", url: SPOTIFY_URL },
    },
  ];
  if (s.linux) {
    steps.push({
      title: "Install Spicetify",
      text: "The free tool that lets Statusify read the lyrics from Spotify.",
      done: false,
      link: { text: "Get Spicetify ↗", url: SPICETIFY_URL },
    });
  }
  steps.push(
    {
      title: "Press Set up below",
      text: s.linux
        ? "A terminal opens and shows the progress. Spotify restarts once."
        : "A window opens and does the rest, including installing the free tool Spicetify. Spotify restarts once.",
      done: s.spotify,
    },
    {
      title: "Play a song",
      text: "Your status appears on Discord by itself. Is Spotify linked to your Discord? Turn off \"Display Spotify as your status\" in Discord's settings, under Connections, or it can cover your lyrics.",
      done: s.spotify && s.uri !== "" && !isYtMusic(s.uri),
    },
  );
  return settle(steps);
}

/** The line under the steps: what is happening now. */
export function guideStatus(player: Player, s: GuideState, setupStarted: boolean): string {
  const steps = guideSteps(player, s);
  if (steps.every((x) => x.done)) return "All set. You can close this.";
  if (player === "riff") return s.riff === "connected" ? "Found Riff. Now play a song." : "Looking for Riff…";
  if (player === "limusic") return isLiMusic(s.reader) ? "Found LiMusic." : "Looking for LiMusic… Open it and play a song.";
  if (player === "aeri") {
    if (s.app === "aeri" && s.ytmusic === "connected") return "Connected to Aeri. Now play a song.";
    return isAeri(s.reader) ? "Found Aeri." : "Looking for Aeri… Open it and play a song.";
  }
  if (player === "spotifast") return s.spotify ? "The normal Spotify app is still open." : "Waiting for a song in Spotifast…";
  if (player !== "spotify") {
    const name = PLAYER_NAMES[player];
    const mine = s.app === player ? s.ytmusic : "";
    if (mine === "connected") return "Connected. Now play a song.";
    if (mine === "waiting") return `Found ${name}. Press Allow there.`;
    if (mine === "denied") return `${name} didn't allow it. Press Ask again, then Allow.`;
    if (mine === "locked") return "Found it. Now turn on Enable companion authorization.";
    return `Looking for ${name}…`;
  }
  if (s.spotify) return "Connected. Now play a song.";
  return setupStarted ? "Setup is running. Follow the window that opened." : "";
}
