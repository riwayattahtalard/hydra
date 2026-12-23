// Sign-in and account pages (the app opens them in its own window) and the
// token routes.

import {
  ACCESS_SECONDS, readToken, refreshSession, requireUser, safeEqual, setPassword, signIn, signToken, signUp, startSession, validateEmail,
} from "../auth.ts";
import { config } from "../config.ts";
import { db } from "../db.ts";
import { ApiError, rateLimit, readBody, route, str, type Ctx } from "../http.ts";
import { escape, localeOf, page } from "../page.ts";
import { isEmpty } from "./move.ts";

const TEXTS = {
  fr: {
    signIn: "Se connecter", signUp: "Créer un compte", login: "Pseudo ou e-mail", username: "Pseudo", password: "Mot de passe",
    email: "E-mail (facultatif)", invite: "Code d'invitation", toSignUp: "Pas encore de compte ?", toSignIn: "Déjà un compte ?",
    current: "Mot de passe actuel", newPassword: "Nouveau mot de passe", newEmail: "Nouvel e-mail", save: "Enregistrer",
    changeEmail: "Changer d'e-mail", changePassword: "Changer de mot de passe", passwordHint: "8 caractères au moins.",
    passwordNote: "Tous vos appareils devront se reconnecter.", twoFactor: "Double authentification",
    noTwoFactor: "Ce serveur ne propose pas la double authentification.", back: "Revenir à l'application",
    done: "C'est fait. Vous pouvez revenir à l'application.", closed: "Les inscriptions sont fermées sur ce serveur.",
    expired: "Cette page a expiré. Rouvrez-la depuis l'application.",
    errors: {
      "auth/wrong-credentials": "Pseudo ou mot de passe incorrect.", "auth/bad-invite": "Code d'invitation incorrect.",
      "auth/bad-username": "Le pseudo doit faire 3 à 24 caractères : lettres, chiffres, point, tiret ou _.",
      "auth/bad-email": "Cet e-mail n'est pas valide.", "auth/weak-password": "Le mot de passe doit faire au moins 8 caractères.",
      "auth/already-used": "Ce pseudo ou cet e-mail est déjà pris.", "request/rate-limited": "Trop d'essais. Réessayez dans quelques minutes.",
    } as Record<string, string>,
    other: "Une erreur est survenue. Réessayez.",
  },
  en: {
    signIn: "Sign in", signUp: "Create an account", login: "Username or email", username: "Username", password: "Password",
    email: "Email (optional)", invite: "Invitation code", toSignUp: "No account yet?", toSignIn: "Already have an account?",
    current: "Current password", newPassword: "New password", newEmail: "New email", save: "Save",
    changeEmail: "Change your email", changePassword: "Change your password", passwordHint: "At least 8 characters.",
    passwordNote: "All your devices will have to sign in again.", twoFactor: "Two-factor authentication",
    noTwoFactor: "This server doesn't offer two-factor authentication.", back: "Back to the app",
    done: "Done. You can go back to the app.", closed: "Sign-ups are closed on this server.",
    expired: "This page has expired. Open it again from the app.",
    errors: {
      "auth/wrong-credentials": "Wrong username or password.", "auth/bad-invite": "Wrong invitation code.",
      "auth/bad-username": "The username must be 3 to 24 characters: letters, digits, dot, dash or _.",
      "auth/bad-email": "This email isn't valid.", "auth/weak-password": "The password must be at least 8 characters.",
      "auth/already-used": "This username or email is already taken.", "request/rate-limited": "Too many tries. Try again in a few minutes.",
    } as Record<string, string>,
    other: "Something went wrong. Try again.",
  },
};
type Texts = (typeof TEXTS)["fr"];

const input = (label: string, name: string, type: string, autocomplete: string, value = "", required = true) =>
  `<label>${escape(label)}<input name="${name}" type="${type}" autocomplete="${autocomplete}" value="${escape(value)}"${required ? " required" : ""}></label>`;
const failure = (texts: Texts, error?: string) => (error ? `<p class="error" role="alert">${escape(texts.errors[error] ?? texts.other)}</p>` : "");

function form(ctx: Ctx, kind: "signin" | "signup", values: URLSearchParams, error?: string, status = 200) {
  const locale = localeOf(ctx);
  const texts = TEXTS[locale];
  const other = (to: string, label: string, action: string) => `<p>${escape(label)} <a href="${ctx.base}/account${to}?lng=${locale}">${escape(action)}</a></p>`;
  if (kind === "signup" && !config.inviteCode && !config.local) {
    return page(ctx, locale, texts.signUp, `<p>${escape(texts.closed)}</p>${other("", texts.toSignIn, texts.signIn)}`, { status });
  }
  const action = `${ctx.base}/account${kind === "signup" ? "/sign-up" : ""}?lng=${locale}`;
  const fields = kind === "signin"
    ? input(texts.login, "login", "text", "username", values.get("login") ?? "") + input(texts.password, "password", "password", "current-password")
    : input(texts.username, "username", "text", "username", values.get("username") ?? "") +
      input(texts.email, "email", "email", "email", values.get("email") ?? "", false) +
      input(texts.password, "password", "password", "new-password") +
      (config.local ? "" : input(texts.invite, "invite", "text", "off", values.get("invite") ?? ""));
  const title = kind === "signin" ? texts.signIn : texts.signUp;
  const link = kind === "signin" ? other("/sign-up", texts.toSignUp, texts.signUp) : other("", texts.toSignIn, texts.signIn);
  return page(ctx, locale, title, `${failure(texts, error)}<form method="post" action="${escape(action)}">${fields}<button>${escape(title)}</button></form>${link}`, { status });
}

function finish(ctx: Ctx, title: string, link: string) {
  const locale = localeOf(ctx);
  return page(ctx, locale, title, `<p>${escape(TEXTS[locale].done)}</p><a class="button" href="${escape(link)}">${escape(TEXTS[locale].back)}</a>`, { goTo: link });
}
function signedIn(ctx: Ctx, userId: string) {
  const payload = Buffer.from(JSON.stringify({ ...startSession(userId), workwondersJwt: "" })).toString("base64");
  return finish(ctx, TEXTS[localeOf(ctx)].signIn, `hydralauncher://auth?payload=${encodeURIComponent(payload)}`);
}

const values = async (ctx: Ctx) => new URLSearchParams((await readBody(ctx.req, 16 * 1024)).toString("utf8"));
const codeOf = (error: unknown): [string, number] => {
  if (error instanceof ApiError) return [error.code, error.status];
  throw error;
};

// The first time on this PC there is no account to sign in to
route("GET", "/account", (ctx) => form(ctx, config.local && isEmpty() ? "signup" : "signin", new URLSearchParams()));
route("GET", "/account/sign-up", (ctx) => form(ctx, "signup", new URLSearchParams()));
route("POST", "/account", async (ctx) => {
  const given = await values(ctx);
  try {
    const login = given.get("login") ?? "";
    rateLimit(`signin:${ctx.ip}`, 10, 5 * 60_000);
    rateLimit(`signin-user:${login.trim().toLowerCase().slice(0, 200)}`, 20, 15 * 60_000);
    return signedIn(ctx, await signIn(login, given.get("password") ?? ""));
  } catch (error) {
    const [code, status] = codeOf(error);
    return form(ctx, "signin", given, code, status);
  }
});
route("POST", "/account/sign-up", async (ctx) => {
  const given = await values(ctx);
  try {
    rateLimit(`signup:${ctx.ip}`, 10, 30 * 60_000);
    if (!config.local && (!config.inviteCode || !safeEqual((given.get("invite") ?? "").trim(), config.inviteCode))) throw new ApiError(403, "auth/bad-invite");
    const id = await signUp({ username: given.get("username") ?? "", email: given.get("email"), password: given.get("password") });
    return signedIn(ctx, id);
  } catch (error) {
    const [code, status] = codeOf(error);
    return form(ctx, "signup", given, code, status);
  }
});

function editPage(ctx: Ctx, kind: "update-email" | "update-password", token: string, error?: string, status = 200) {
  const locale = localeOf(ctx);
  const texts = TEXTS[locale];
  const title = kind === "update-email" ? texts.changeEmail : texts.changePassword;
  if (!readToken(token, "access")) return page(ctx, locale, title, `<p class="error">${escape(texts.expired)}</p>`, { status: 401 });
  const field = kind === "update-email"
    ? input(texts.newEmail, "email", "email", "email")
    : input(texts.newPassword, "newPassword", "password", "new-password") + `<p>${escape(texts.passwordHint)} ${escape(texts.passwordNote)}</p>`;
  return page(
    ctx, locale, title,
    `${failure(texts, error)}<form method="post" action="${ctx.base}/account/${kind}?lng=${locale}"><input type="hidden" name="token" value="${escape(token)}">${input(texts.current, "password", "password", "current-password")}${field}<button>${escape(texts.save)}</button></form>`,
    { status },
  );
}
for (const kind of ["update-email", "update-password"] as const) {
  route("GET", `/account/${kind}`, (ctx) => editPage(ctx, kind, ctx.query.get("token") ?? ""));
  route("POST", `/account/${kind}`, async (ctx) => {
    const given = await values(ctx);
    const token = given.get("token") ?? "";
    const userId = readToken(token, "access");
    if (!userId) return editPage(ctx, kind, token);
    try {
      rateLimit(`edit:${userId}`, 10, 15 * 60_000);
      const { username } = db.get("SELECT username FROM users WHERE id = ?", userId)!;
      await signIn(username, given.get("password") ?? "");
      if (kind === "update-password") await setPassword(userId, given.get("newPassword"));
      else {
        const email = validateEmail(given.get("email"));
        if (!email) throw new ApiError(400, "auth/bad-email");
        if (db.get("SELECT 1 FROM users WHERE email = ? AND id <> ?", email, userId)) throw new ApiError(409, "auth/already-used");
        db.run("UPDATE users SET email = ? WHERE id = ?", email, userId);
      }
    } catch (error) {
      const [code, status] = codeOf(error);
      return editPage(ctx, kind, token, code, status);
    }
    const texts = TEXTS[localeOf(ctx)];
    return finish(ctx, kind === "update-email" ? texts.changeEmail : texts.changePassword, "hydralauncher://update-account");
  });
}
const noTwoFactor = (ctx: Ctx) => {
  const locale = localeOf(ctx);
  return page(ctx, locale, TEXTS[locale].twoFactor, `<p>${escape(TEXTS[locale].noTwoFactor)}</p>`);
};
route("GET", "/account/two-factor", noTwoFactor);
route("GET", "/account/two-factor/setup", noTwoFactor);

route("POST", "/auth/refresh", async (ctx) => {
  rateLimit(`refresh:${ctx.ip}`, 60, 60_000);
  return refreshSession(str((await ctx.json()).refreshToken, "auth/invalid-refresh-token", 200));
});
route("POST", "/auth/realtime", (ctx) => ({
  token: signToken(requireUser(ctx), ACCESS_SECONDS, "realtime"),
  url: `${ctx.base.replace(/^http/, "ws")}/realtime`,
  expiresIn: ACCESS_SECONDS,
}));
