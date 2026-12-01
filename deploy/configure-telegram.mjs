// The bot's menu button opens the tactical Mini App (T-UI-03): setChatMenuButton
// with a web_app button on TG_WEBAPP_URL, then getChatMenuButton to check it.
// Nothing else of the bot (name, description, commands) is changed.
//   cd client && npm run telegram:configure            (reads ../.env)
//   node --env-file=.env deploy/configure-telegram.mjs [--dry-run]
// The token stays in this process: it is never printed, logged or sent anywhere but api.telegram.org.
const webapp = process.env.TG_WEBAPP_URL?.trim();
let url;
try {
  url = new URL(webapp);
  if (url.protocol !== "https:" || url.username || url.password) throw new Error();
} catch {
  console.error("Fill TG_WEBAPP_URL in .env with the public HTTPS address of the Mini App.");
  process.exit(1);
}
const text = process.env.TG_MENU_TEXT?.trim() || "Тактический бой";
const menu = { type: "web_app", text, web_app: { url: url.href } };
if (process.argv.includes("--dry-run")) {
  console.log(JSON.stringify({ method: "setChatMenuButton", menu_button: menu }, null, 2));
  process.exit(0);
}
const token = process.env.TG_BOT_TOKEN?.trim();
if (!token || !/^\d+:[A-Za-z0-9_-]+$/.test(token)) {
  console.error("Fill TG_BOT_TOKEN in .env with the token from @BotFather.");
  process.exit(1);
}
async function call(method, body) {
  const response = await fetch(`https://api.telegram.org/bot${token}/${method}`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body ?? {}),
    signal: AbortSignal.timeout(15000),
  });
  const result = await response.json();
  if (!response.ok || result.ok !== true) throw new Error(`${method}: ${result.description ?? response.status}`);
  return result.result;
}
try {
  const me = await call("getMe");
  const expected = process.env.TG_BOT_USERNAME?.trim().replace(/^@/, "");
  if (expected && expected.toLowerCase() !== String(me.username).toLowerCase()) {
    console.error(`The token belongs to @${me.username}, not @${expected} (TG_BOT_USERNAME); nothing changed.`);
    process.exit(1);
  }
  await call("setChatMenuButton", { menu_button: menu });
  const now = await call("getChatMenuButton");
  if (now.type !== "web_app" || now.web_app?.url !== url.href) throw new Error("getChatMenuButton: the button did not change");
  console.log(`@${me.username}: menu button «${now.text}» opens ${now.web_app.url}`);
} catch (e) {
  // Only Telegram's description or the method name: a fetch error could carry the URL with the token.
  const msg = e instanceof Error && /^[a-zA-Z]+: /.test(e.message) ? e.message.replaceAll(token, "<token>") : "no answer from the Bot API";
  console.error(`Telegram did not confirm the menu button (${msg}). Check the token and access to the Bot API.`);
  process.exitCode = 1;
}
