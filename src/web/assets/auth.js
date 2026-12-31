"use strict";

function showLogin() {
  stopPolling();
  $("login").classList.remove("hidden");
  $("login-form").classList.remove("hidden");
  $("login-locked").classList.add("hidden");
  $("auth-warning").classList.add("hidden");
}

async function checkAuth() {
  const response = await fetch("/api/v1/auth/state");
  if (!response.ok) throw new Error("could not read auth state");
  const state = await response.json();

  const needsLogin = state.auth_required && !state.authenticated;
  $("login").classList.toggle("hidden", !needsLogin);
  $("auth-warning").classList.toggle("hidden", state.auth_required);
  $("login-form").classList.toggle("hidden", needsLogin && !state.password_set);
  $("login-locked").classList.toggle("hidden", !needsLogin || state.password_set);
  showTlsHint(state);
  return state;
}

function showTlsHint(state) {
  const hint = $("tls-hint");
  if (!state.tls) {
    hint.textContent = "Takes effect after a restart. The browser must trust the bloxy CA.";
    return;
  }
  const url = `https://${location.host}`;
  hint.textContent =
    location.protocol === "https:"
      ? `Served at ${url}. The browser must trust the bloxy CA. A change takes effect after a restart.`
      : `Restart bloxy, then open ${url}. The browser must trust the bloxy CA.`;
}

function wireAuth() {
  $("login-form").addEventListener("submit", submitLogin);
  $("sign-out").addEventListener("click", signOut);
  $("change-password").addEventListener("submit", changePassword);
  $("generate-token").addEventListener("click", generateToken);
  $("revoke-token").addEventListener("click", revokeToken);
  $("copy-token").addEventListener("click", copyToken);
}

async function submitLogin(event) {
  event.preventDefault();
  const button = event.submitter || $("login-submit");
  $("login-error").textContent = "";
  try {
    await withBusy(button, () =>
      api("/api/v1/auth/login", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ password: $("login-password").value }),
      }),
    );
    $("login-password").value = "";
    await loadInterface();
  } catch (error) {
    $("login-error").textContent = error.message;
  }
}

async function signOut() {
  try {
    await api("/api/v1/auth/logout", { method: "POST" });
  } catch (error) {
    setSaveState(`Sign out failed: ${error.message}`, "failed");
    return;
  }
  $("login-password").value = "";
  $("login-error").textContent = "";
  showLogin();
}

async function changePassword(event) {
  event.preventDefault();
  const message = $("password-message");
  const next = $("password-new").value;
  const confirm = $("password-confirm").value;
  if (next !== confirm) {
    setMessage(message, "New passwords do not match.", true);
    return;
  }
  if ([...next].length < 8) {
    setMessage(message, "Password must be at least 8 characters.", true);
    return;
  }

  const button = event.submitter || $("password-submit");
  try {
    await withBusy(button, async () => {
      await api("/api/v1/auth/password", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          current: $("password-current").value,
          new: next,
        }),
      });
    });
    $("password-current").value = "";
    $("password-new").value = "";
    $("password-confirm").value = "";
    setMessage(message, "Password changed. Other sessions were signed out.", false);
  } catch (error) {
    setMessage(message, error.message, true);
  }
}

async function generateToken() {
  const button = $("generate-token");
  const message = $("token-message");
  try {
    const issued = await withBusy(button, () =>
      api("/api/v1/auth/token", { method: "POST" }),
    );
    $("token-value").value = issued.token;
    $("token-once").classList.remove("hidden");
    $("copy-token").textContent = "Copy";
    setMessage(message, "Copy this token now. It will not be shown again.", false);
  } catch (error) {
    setMessage(message, error.message, true);
  }
}

async function revokeToken() {
  const message = $("token-message");
  try {
    await api("/api/v1/auth/token", { method: "DELETE" });
    $("token-value").value = "";
    $("token-once").classList.add("hidden");
    setMessage(message, "API token revoked.", false);
  } catch (error) {
    setMessage(message, error.message, true);
  }
}

async function copyToken() {
  const input = $("token-value");
  input.focus();
  input.select();
  try {
    await navigator.clipboard.writeText(input.value);
    $("copy-token").textContent = "Copied";
  } catch (_) {
    $("copy-token").textContent = "Copy";
  }
}
