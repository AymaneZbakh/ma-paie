// Faux portail équipage + fausse page de connexion ADFS, avec le même enchaînement que les vrais.
import { createServer } from "node:http";
import { readFileSync } from "node:fs";
const listen = (s) => new Promise((r) => s.listen(0, "127.0.0.1", () => r(`http://127.0.0.1:${s.address().port}`)));
const body = async (req) => { let t = ""; for await (const c of req) t += c; return new URLSearchParams(t); };

const FERIES = readFileSync(new URL("../fixtures/feries.ics", import.meta.url), "utf8");

export async function fakePortal(roster) {
  const st = { roster, mode: "ok", attempts: [], hits: 0, sessions: new Set(), landing: "/access/home", feries: FERIES, checks: [] };
  const html = (res, t, h = {}) => { res.writeHead(200, { "content-type": "text/html", ...h }); res.end(t); };
  let portal, login;
  const portalSrv = createServer(async (req, res) => {
    const url = new URL(req.url, portal);
    if (req.method === "POST" && url.pathname === "/saml") {
      await body(req); const id = String(Math.random()); st.sessions.add(id);
      res.writeHead(302, { "set-cookie": `S=${id}; path=/; httponly`, location: st.landing }); return res.end();
    }
    if (url.pathname === "/feries.ics") { st.checks.push(req.headers); res.writeHead(st.feries ? 200 : 503); return res.end(st.feries ?? ""); }
    if (url.pathname === "/access/home") return html(res, "<h1>Portail</h1>");
    if (url.pathname !== "/access/rs/crew/roster/v1") { res.writeHead(404); return res.end(); }
    st.hits++;
    if (st.delay) await new Promise((r) => setTimeout(r, st.delay));
    const id = /S=([^;]+)/.exec(req.headers.cookie ?? "")?.[1];
    if (!st.sessions.has(id)) return html(res, `<title>Authentication Redirect</title><body onload="document.forms[0].submit()"><form method="POST" action="${login}/adfs/ls/"><input type="hidden" name="SAMLRequest" value="x"></form>`);
    if (st.mode === "garbage") return html(res, '{"error":"maintenance"}', { "content-type": "application/json" });
    res.writeHead(200, { "content-type": "application/json" }); res.end(JSON.stringify(st.roster));
  });
  // `auto` : la page envoie elle-même les champs préremplis, pour le simulateur où personne ne touche l'écran.
  const auto = (id, value) => (st.auto ? `<script>setInterval(() => { const e = document.getElementById("${id}"); ${value ? `e.value = "${value}";` : ""} if (e.value) document.forms[0].submit(); }, ${st.auto})</script>` : "");
  const form = (err = "") => `<title>Connexion</title><form method="post" id="loginForm" action="/adfs/ls/"><div id="error"><span id="errorText">${err}</span></div><input id="userNameInput" name="UserName" type="email"><input id="passwordInput" name="Password" type="password"><span id="submitButton" onclick="document.forms[0].submit()">Connexion</span></form>${auto("passwordInput")}`;
  const grant = () => `<body onload="document.forms[0].submit()"><form method="POST" action="${portal}/saml"><input type="hidden" name="SAMLResponse" value="y"></form>`;
  const loginSrv = createServer(async (req, res) => {
    const b = await body(req);
    if (b.has("code")) return html(res, b.get("code") === "123" ? grant() : "non");
    if (!b.has("UserName")) return html(res, form());
    st.attempts.push([b.get("UserName"), b.get("Password")]);
    if (b.get("Password") !== `bon "mot' de\\passe`) return html(res, form("ID d’utilisateur ou mot de passe incorrect."));
    if (st.mode === "code") return html(res, `<h1>Code</h1><form method="post" action="/adfs/ls/"><input name="code" id="code"><button>OK</button></form>${auto("code", "123")}`);
    html(res, grant());
  });
  portal = await listen(portalSrv); login = await listen(loginSrv);
  return { st, env: { MA_PAIE_ROSTER: `${portal}/access/rs/crew/roster/v1`, MA_PAIE_LOGIN: login, MA_PAIE_FERIES: `${portal}/feries.ics` },
    close() { for (const s of [portalSrv, loginSrv]) { s.closeAllConnections(); s.close(); } } };
}
