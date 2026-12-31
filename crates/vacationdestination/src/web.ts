// The browser build's storage and start form (docs/web.md), for
// src/web.rs. Everything is kept in one IndexedDB database:
//
// - "cd": the game's CD image the player picked, as the Blob the file
//   input gave (key "image": { blob, name, size }). IndexedDB keeps
//   Blobs without reading them into memory, in every browser and on the
//   page's own thread.
// - "files": the port's own files, the saves (MAPS/*.map), the high
//   scores and settings.ini, by their path below the storage's mount
//   point, as Uint8Arrays. A SoundFont the player picked is kept here
//   too (soundfont/NAME.sf2), where the game looks for one.
//
// Nothing is sent anywhere, and the files come from the player; but the
// free data, for playing without the CD, is fetched from beside the page
// (fetchFree).
//
// Saved games also go in and out as files: one dropped onto the page
// waits in `dropped` until the game takes it (takeDropped), and
// downloadFile hands one to the browser as a download.
//
// This is TypeScript: build.rs compiles it with tsc into web.js beside it
// (ignored by git) for the wasm32 build, which src/web.rs imports.

// The CD image in "cd", under the key "image".
interface StoredCd {
  blob: Blob;
  name: string;
  size: number;
}

// A file: its path (or name) and its bytes.
type FileEntry = [string, Uint8Array];

const DB = "vacationdestination";
// The database's name before the port was VacationDestination: a new
// database takes over what it holds, which then goes.
const OLD_DB = "holiday-island";
let opened: Promise<IDBDatabase> | null = null;

function db(): Promise<IDBDatabase> {
  if (!opened) {
    // Set by the upgrade, read once the database is open: outside the
    // executor, so the `then` below sees it.
    let created = false;
    opened = new Promise<IDBDatabase>((resolve, reject) => {
      const req = indexedDB.open(DB, 1);
      req.onupgradeneeded = () => {
        created = true;
        req.result.createObjectStore("cd");
        req.result.createObjectStore("files");
      };
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => reject(req.error);
    }).then(async (d) => {
      if (created) {
        await migrate(d).catch((e) => console.error("storage: moving the old database:", e));
      }
      return d;
    });
  }
  return opened;
}

// Copies the stores of OLD_DB, if there is one, into `target` and
// deletes it. Opening a database that doesn't exist creates it: that
// upgrade is aborted, which leaves none.
async function migrate(target: IDBDatabase): Promise<void> {
  const old = await new Promise<IDBDatabase | null>((resolve) => {
    const req = indexedDB.open(OLD_DB);
    req.onupgradeneeded = () => req.transaction?.abort();
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => resolve(null);
  });
  if (!old) {
    return;
  }
  const names = ["cd", "files"].filter((n) => old.objectStoreNames.contains(n));
  const entries: Record<string, [IDBValidKey[], unknown[]]> = {};
  if (names.length) {
    // Every request goes out before the first await, while the
    // transaction is active.
    const tx = old.transaction(names, "readonly");
    const reads = names.map((n) => {
      const s = tx.objectStore(n);
      return Promise.all([request(s.getAllKeys()), request(s.getAll())]);
    });
    (await Promise.all(reads)).forEach((r, i) => (entries[names[i]] = r));
  }
  old.close();
  if (names.length) {
    const tx = target.transaction(names, "readwrite");
    for (const n of names) {
      const [keys, values] = entries[n];
      const s = tx.objectStore(n);
      keys.forEach((k, i) => s.put(values[i], k));
    }
    await done(tx);
  }
  await request(indexedDB.deleteDatabase(OLD_DB));
}

function request<T>(req: IDBRequest<T>): Promise<T> {
  return new Promise<T>((resolve, reject) => {
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

async function store(name: string, mode: IDBTransactionMode): Promise<IDBObjectStore> {
  return (await db()).transaction(name, mode).objectStore(name);
}

function done(tx: IDBTransaction): Promise<void> {
  return new Promise<void>((resolve, reject) => {
    tx.oncomplete = () => resolve();
    tx.onerror = () => reject(tx.error);
    tx.onabort = () => reject(tx.error);
  });
}

// The changes to "files", one after the other in the order the game
// made them.
let queue: Promise<void> = Promise.resolve();

function change(f: (s: IDBObjectStore) => void): void {
  queue = queue
    .then(async () => {
      const s = await store("files", "readwrite");
      f(s);
      await done(s.transaction);
    })
    .catch((e) => console.error("storage:", e));
}

export function putFile(path: string, data: Uint8Array): void {
  // `data` is a view of the module's memory: copy it now.
  const copy = new Uint8Array(data);
  change((s) => s.put(copy, path));
}

export function deleteFile(path: string): void {
  change((s) => s.delete(path));
}

export async function storedFiles(): Promise<FileEntry[]> {
  await queue;
  const s = await store("files", "readonly");
  const [keys, values] = await Promise.all([request(s.getAllKeys()), request<unknown[]>(s.getAll())]);
  // putFile and storeSoundFont store nothing but Uint8Arrays.
  return keys.map((k, i): FileEntry => [String(k), new Uint8Array(values[i] as Uint8Array)]);
}

export async function readBlob(blob: Blob, start: number, end: number): Promise<Uint8Array> {
  return new Uint8Array(await blob.slice(start, end).arrayBuffer());
}

export async function forgetCd(): Promise<void> {
  const s = await store("cd", "readwrite");
  s.delete("image");
  await done(s.transaction);
}

async function storeSoundFont(file: File): Promise<void> {
  const data = new Uint8Array(await file.arrayBuffer());
  const s = await store("files", "readwrite");
  const keys = await request(s.getAllKeys());
  for (const k of keys) {
    if (String(k).startsWith("soundfont/")) s.delete(k);
  }
  s.put(data, "soundfont/" + file.name.replace(/[/\\]/g, "_"));
  await done(s.transaction);
}

function size(n: number): string {
  return (n / (1024 * 1024)).toFixed(0) + " MB";
}

// The free data `name`, from beside the page. The browser's own cache
// keeps it.
export async function fetchFree(name: string): Promise<Blob> {
  const response = await fetch(name);
  if (!response.ok) throw new Error(`${name}: ${response.status} ${response.statusText}`);
  return response.blob();
}

// Shows the start form (#setup) and resolves to the CD image once the
// player presses Start with one, the pressing being the user gesture the
// browser wants before the game's sound may start; or to null for the
// free data, once they press Play without the CD. A newly picked image
// (and SoundFont) is stored first. `free`: the page was asked for the
// free data (?free), so the form asks for no CD. `error` says why the
// last one didn't do.
export async function chooseCd(error: string, free: boolean): Promise<Blob | null> {
  // The page's element `id`, which is a `type`.
  const $ = <T extends HTMLElement>(id: string, type: new () => T): T => {
    const e = document.getElementById(id);
    if (!(e instanceof type)) throw new Error(`the page has no ${type.name} #${id}`);
    return e;
  };
  let stored: StoredCd | undefined;
  try {
    stored = await request<StoredCd | undefined>((await store("cd", "readonly")).get("image"));
  } catch (e) {
    console.error("storage:", e);
  }
  const files = await storedFiles().catch((): FileEntry[] => []);
  const font = files.find(([k]) => k.startsWith("soundfont/"));
  $("setup", HTMLDivElement).hidden = false;
  $("setup-error", HTMLParagraphElement).textContent = error || "";
  $("setup-error", HTMLParagraphElement).hidden = !error;
  $("cd-stored", HTMLParagraphElement).hidden = !stored;
  if (stored) $("cd-name", HTMLSpanElement).textContent = `${stored.name} (${size(stored.size)})`;
  $("sf-stored", HTMLParagraphElement).hidden = !font;
  if (font) $("sf-name", HTMLSpanElement).textContent = font[0].slice("soundfont/".length);
  const cd = $("cd-file", HTMLInputElement);
  cd.value = "";
  const update = () => ($("start", HTMLButtonElement).disabled = !(stored || cd.files?.length));
  cd.onchange = update;
  update();
  $("cd", HTMLDivElement).hidden = free;
  $("start", HTMLButtonElement).hidden = free;
  $(free ? "start-free" : "start", HTMLButtonElement).focus();
  return new Promise<Blob | null>((resolve) => {
    const start = async (withCd: boolean) => {
      $("start", HTMLButtonElement).disabled = true;
      $("start-free", HTMLButtonElement).disabled = true;
      let blob = stored && stored.blob;
      const file = withCd ? cd.files?.[0] : undefined;
      const note: string[] = [];
      if (file) {
        blob = file;
        try {
          const s = await store("cd", "readwrite");
          s.put({ blob: file, name: file.name, size: file.size }, "image");
          await done(s.transaction);
        } catch (e) {
          console.error("storage:", e);
          note.push("The browser didn't keep the CD image; it asks again next time.");
        }
      }
      const sf = $("sf-file", HTMLInputElement).files?.[0];
      if (sf) {
        try {
          await storeSoundFont(sf);
        } catch (e) {
          console.error("storage:", e);
          note.push("The browser didn't keep the SoundFont.");
        }
      }
      // Asks the browser not to clear the storage when space runs low.
      if (navigator.storage && navigator.storage.persist) navigator.storage.persist().catch(() => {});
      for (const n of note) console.warn(n);
      $("start-free", HTMLButtonElement).disabled = false;
      if (withCd && !blob) {
        // (Start is disabled without an image: not reached)
        $("start", HTMLButtonElement).disabled = false;
        return;
      }
      $("setup", HTMLDivElement).hidden = true;
      resolve(withCd && blob ? blob : null);
    };
    $("start", HTMLButtonElement).onclick = () => start(true);
    $("start-free", HTMLButtonElement).onclick = () => start(false);
  });
}

// Files dropped onto the page once the game runs, read, oldest first:
// [name, Uint8Array].
const dropped: FileEntry[] = [];

// Takes drops on the whole page from now on (the start form's file
// inputs have theirs before the game starts): the browser would open the
// file instead.
export function watchDrops(): void {
  const files = (e: DragEvent): e is DragEvent & { dataTransfer: DataTransfer } =>
    !!e.dataTransfer && Array.from(e.dataTransfer.types).includes("Files");
  window.addEventListener("dragover", (e) => {
    if (!files(e)) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = "copy";
  });
  window.addEventListener("drop", (e) => {
    if (!files(e)) return;
    e.preventDefault();
    for (const file of e.dataTransfer.files) {
      file.arrayBuffer().then(
        (data) => dropped.push([file.name, new Uint8Array(data)]),
        (err) => console.error("drop:", file.name, err),
      );
    }
  });
}

// The oldest drop not taken yet, or undefined.
export function takeDropped(): FileEntry | undefined {
  return dropped.shift();
}

// Hands `data` to the browser as a download called `name`.
export function downloadFile(name: string, data: Uint8Array): void {
  const url = URL.createObjectURL(new Blob([new Uint8Array(data)], { type: "application/octet-stream" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  a.style.display = "none";
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 60000);
}
