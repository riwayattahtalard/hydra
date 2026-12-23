// First import of every test: the settings are read as soon as any other
// module loads. An empty data folder of its own, never the real one.

import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

process.env.DATA_DIR = mkdtempSync(join(tmpdir(), "marelle-test-"));
Object.assign(process.env, { INVITE_CODE: "letmein", CATALOGUE_SYNC: "0", PUBLIC_URL: "", TRUST_PROXY: "0", QUOTA_MB: "1", INCLUDE_ADULT: "0" });
