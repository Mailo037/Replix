/**
 * What the page keeps for itself (links, the folded rail, the editor's sizes) was stored under
 * "replix." while Moki was called that. It moves to "moki." once, before anything reads it.
 */
export function takeOverOldKeys(storage: Storage) {
  const old = Array.from({ length: storage.length }, (_, i) => storage.key(i)!).filter((key) => key.startsWith("replix."));
  for (const key of old) {
    const now = key.replace("replix.", "moki.");
    if (storage.getItem(now) === null) storage.setItem(now, storage.getItem(key)!);
    storage.removeItem(key);
  }
}
