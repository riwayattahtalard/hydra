// What people report about each other's pictures and words: shown in the
// inbox, where an admin can remove it.

import { db } from "./db.ts";
import { removeFile } from "./files.ts";
import type { StoredFile } from "./support.ts";
import { parseJson } from "./util.ts";

export interface Reported {
  author: string;
  text: string;
  files: StoredFile[];
  /** Absent for a message between two people: it can only be read here. */
  remove?: () => Promise<void>;
}
const picture = (key: string, type = "image/jpeg"): StoredFile => ({ key, name: `image.${type.split("/")[1]}`, type, size: 0 });
const drop = (table: string, id: string, keys: string[] = []) => async () => {
  db.run(`DELETE FROM ${table} WHERE id = ?`, id);
  for (const key of keys) await removeFile(key);
};

/** The content a report names, or null once it is gone. */
export function reported(kind: string, reporter: string | null): Reported | null {
  const [, what, id = "", who = ""] = /^report (screenshot|souvenir|comment|message) (\S+)(?: (?:of|from) (\S+))?$/.exec(kind) ?? [];
  if (what === "screenshot") {
    const row = db.get("SELECT * FROM screenshots WHERE id = ?", id);
    return row ? { author: row.user_id, text: row.description ?? "", files: [picture(row.image)], remove: drop("screenshots", id, [row.image, row.thumbnail]) } : null;
  }
  if (what === "souvenir") {
    const row = db.get("SELECT * FROM souvenirs WHERE id = ?", id);
    return row ? { author: row.user_id, text: parseJson<string[]>(row.names, []).join(", "), files: [picture(row.image, row.type)], remove: drop("souvenirs", id, [row.image]) } : null;
  }
  if (what === "comment") {
    const row = db.get("SELECT * FROM screenshot_comments WHERE id = ?", id);
    return row ? { author: row.user_id, text: row.html, files: [], remove: drop("screenshot_comments", id) } : null;
  }
  if (what === "message" && reporter) {
    const chat = [reporter, who].sort().join(":");
    const row = db.get("SELECT * FROM messages WHERE chat = ? AND seq = ?", chat, Number(id));
    const files = db.all("SELECT file, type FROM chat_files WHERE chat = ? AND seq = ? ORDER BY position", chat, Number(id));
    return row ? { author: row.sender_id, text: row.body, files: files.map((file) => picture(file.file, file.type)) } : null;
  }
  return null;
}
