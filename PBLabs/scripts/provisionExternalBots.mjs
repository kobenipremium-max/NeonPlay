import { randomBytes } from "node:crypto";
import { readFile, rename, writeFile } from "node:fs/promises";
import { setTimeout as wait } from "node:timers/promises";

const accountsFile = process.argv[2];
if (!accountsFile) throw new Error("Pass the private account file path");
const api = "http://127.0.0.1:8090";
const names = ["Arga", "Bara", "Damar", "Dara", "Dimas", "Fajar", "Ganes", "Jati", "Kirana", "Langit",
  "Laras", "Nala", "Nara", "Raka", "Rani", "Raya", "Saka", "Sena", "Tara", "Wira"];
const callsigns = ["Volt", "Vanta", "Komet", "Awan", "Badai"];
const accounts = JSON.parse(await readFile(accountsFile, "utf8").catch((error) => {
  if (error.code === "ENOENT") return "{}";
  throw error;
}));

async function save() {
  await writeFile(`${accountsFile}.new`, JSON.stringify(accounts), { mode: 0o600 });
  await rename(`${accountsFile}.new`, accountsFile);
}

async function post(path, payload) {
  for (;;) {
    const res = await fetch(`${api}${path}`, {
      method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(payload),
      signal: AbortSignal.timeout(12000),
    });
    if (res.status === 429) { await wait(65000); continue; }
    return res;
  }
}

for (const callsign of callsigns) {
  for (const name of names) {
    const username = `${name}${callsign}_AI`;
    if (accounts[username]?.token) continue;
    if (!accounts[username]) {
      accounts[username] = { password: randomBytes(24).toString("base64url") };
      await save();
    }
    const payload = { username, password: accounts[username].password };
    let res = await post("/api/register", payload);
    if (res.status === 409) res = await post("/api/login", payload);
    const body = await res.json();
    if (!res.ok || !body.token) throw new Error(`Could not provision ${username}: HTTP ${res.status}`);
    accounts[username].token = body.token;
    await save();
    console.log(`Provisioned ${Object.values(accounts).filter((account) => account.token).length}/100`);
    await wait(3250);
  }
}
