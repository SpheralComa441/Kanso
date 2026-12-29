import { useEffect, useRef, useState } from "react";
import { AppWindow, ExternalLink, Globe, LogIn, LogOut } from "lucide-react";
import { useI18n, type MessageKey } from "../i18n";
import {
  isRunningInTauri,
  listStoreAccounts,
  openStoreSignIn,
  cancelStoreSignInBrowser,
  storeSignIn,
  storeSignInBrowser,
  storeSignInWindow,
  storeSignOut,
  watchStoreAccounts,
} from "../lib/backend";
import { useFeatures } from "../lib/features";
import { PLATFORM_META } from "../lib/platforms";
import type { GamePlatform, StoreAccountInfo } from "../types/game";

/** What the sign-in page of each store ends on, and what to copy from it. */
const STEP_TWO: Partial<Record<GamePlatform, MessageKey>> = {
  epic: "accounts.step2.epic",
  gog: "accounts.step2.gog",
};

/**
 * What stays on the PC after a sign-in in the store's window: Ubisoft issues session tickets
 * (kept encrypted), the other stores only their site's cookies (kept by the window's own
 * browser profile).
 */
const KEPT_AFTER_WINDOW: Partial<Record<GamePlatform, MessageKey>> = {
  ubisoft: "accounts.window.kept.ubisoft",
};

interface StoreAccountsSettingsProps {
  /** Re-read the accounts whenever the dialog opens: a session may have expired meanwhile. */
  isOpen: boolean;
  /** Someone just signed in: the library has games to fetch. */
  onSignedIn: () => void;
}

/**
 * The stores Kanso can sign in to. Signing in always happens on the store's own page: in the
 * browser, after which the user pastes here the code that page ends on, or in a window of
 * Kanso that shows the store's page. The password never passes through this panel, nor
 * through Kanso at all. Nothing here waits for the Save button of the dialog: an account is
 * signed in or out as soon as it is asked.
 */
export function StoreAccountsSettings({ isOpen, onSignedIn }: StoreAccountsSettingsProps) {
  const { t } = useI18n();
  // The account of a store whose games cannot run here has nothing to offer
  const { scanners } = useFeatures();
  const [accounts, setAccounts] = useState<StoreAccountInfo[]>([]);
  /** The store whose sign-in steps are showing. */
  const [signingIn, setSigningIn] = useState<GamePlatform | null>(null);
  const [pasted, setPasted] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [justSignedIn, setJustSignedIn] = useState<GamePlatform | null>(null);
  /** The store whose sign-in window is open, waiting for the user. */
  const [windowOpenFor, setWindowOpenFor] = useState<GamePlatform | null>(null);
  /** Something to say about the last sign-in in a window (closed, or library not read). */
  const [notice, setNotice] = useState<string | null>(null);
  const browserSignInActiveRef = useRef(false);

  useEffect(() => {
    if (!isOpen) {
      if (browserSignInActiveRef.current) {
        browserSignInActiveRef.current = false;
        void cancelStoreSignInBrowser().catch(() => {});
      }
      return;
    }
    let active = true;
    let stopWatching: (() => void) | null = null;
    setSigningIn(null);
    setPasted("");
    setError(null);
    setNotice(null);
    setJustSignedIn(null);
    const refresh = () => {
      listStoreAccounts()
        .then((listed) => {
          if (active) setAccounts(listed);
        })
        .catch(() => {
          if (active) setAccounts([]);
        });
    };
    refresh();
    void watchStoreAccounts(refresh)
      .then((unlisten) => {
        if (active) stopWatching = unlisten;
        else unlisten();
      })
      .catch(() => {});
    return () => {
      active = false;
      stopWatching?.();
      if (browserSignInActiveRef.current) {
        browserSignInActiveRef.current = false;
        void cancelStoreSignInBrowser().catch(() => {});
      }
    };
  }, [isOpen]);

  const replace = (info: StoreAccountInfo) =>
    setAccounts((current) =>
      current.map((account) => (account.platform === info.platform ? info : account))
    );

  const failure = (err: unknown) => setError(typeof err === "string" ? err : t("accounts.error"));

  const connect = async (platform: GamePlatform) => {
    setBusy(true);
    setError(null);
    try {
      replace(await storeSignIn(platform, pasted));
      setSigningIn(null);
      setPasted("");
      setJustSignedIn(platform);
      onSignedIn();
    } catch (err) {
      failure(err);
    } finally {
      setBusy(false);
    }
  };

  /**
   * Opens the store's own sign-in page, in a window of Kanso or in the user's browser, and
   * waits for the user to be done.
   */
  const signInInWindow = async (platform: GamePlatform, inBrowser = false) => {
    setWindowOpenFor(platform);
    if (inBrowser) browserSignInActiveRef.current = true;
    setError(null);
    setNotice(null);
    try {
      const outcome = await (inBrowser ? storeSignInBrowser(platform) : storeSignInWindow(platform));
      replace(outcome.account);
      if (outcome.signedIn) {
        setSigningIn(null);
        setJustSignedIn(platform);
        setNotice(outcome.note);
        onSignedIn();
      } else {
        setNotice(t(inBrowser ? "accounts.browser.cancelled" : "accounts.window.closed"));
      }
    } catch (err) {
      failure(err);
    } finally {
      if (inBrowser) browserSignInActiveRef.current = false;
      setWindowOpenFor(null);
    }
  };

  const signOut = async (account: StoreAccountInfo) => {
    setError(null);
    setNotice(null);
    try {
      await storeSignOut(account.platform);
      replace({
        ...account,
        connected: false,
        displayName: null,
        needsSignIn: false,
        library: null,
      });
      setJustSignedIn(null);
    } catch (err) {
      failure(err);
    }
  };

  if (accounts.length === 0) return null;

  return (
    <div className="space-y-2">
      {accounts.filter((account) => scanners.includes(account.platform)).map((account) => {
        const store = PLATFORM_META[account.platform].label;
        const open = signingIn === account.platform;
        const signedIn = account.connected && !account.needsSignIn;
        const status = !account.connected
          ? t("accounts.notConnected")
          : account.needsSignIn
            ? t("accounts.expired")
            : account.displayName
              ? t("accounts.connectedAs", { name: account.displayName })
              : t("accounts.connected");

        return (
          <div
            key={account.platform}
            data-account={account.platform}
            className="rounded-lg border border-oled-border bg-oled-bg/60 px-3 py-2.5"
          >
            <div className="flex items-center justify-between gap-3">
              <div className="min-w-0">
                <p className="text-xs font-medium text-zinc-100">{store}</p>
                <p
                  data-account-status
                  className={`truncate text-2xs ${
                    account.needsSignIn ? "text-amber-300" : "text-zinc-500"
                  }`}
                >
                  {status}
                </p>
                {signedIn && account.library && (
                  <p data-account-library className="mt-0.5 text-2xs leading-relaxed text-zinc-500">
                    {account.library}
                  </p>
                )}
              </div>
              {signedIn ? (
                <button
                  id={`account-sign-out-${account.platform}`}
                  type="button"
                  onClick={() => void signOut(account)}
                  className="inline-flex shrink-0 items-center gap-1.5 rounded-lg border border-oled-border px-2.5 py-1.5 text-xs text-zinc-300 transition-colors hover:border-zinc-600 hover:text-zinc-100"
                >
                  <LogOut className="h-3.5 w-3.5" />
                  <span>{t("accounts.signOut")}</span>
                </button>
              ) : (
                <button
                  id={`account-sign-in-${account.platform}`}
                  type="button"
                  aria-expanded={open}
                  disabled={windowOpenFor !== null}
                  onClick={() => {
                    setSigningIn(open ? null : account.platform);
                    setPasted("");
                    setError(null);
                    setNotice(null);
                  }}
                  className="inline-flex shrink-0 items-center gap-1.5 rounded-lg border border-oled-border px-2.5 py-1.5 text-xs text-zinc-200 transition-colors hover:border-zinc-600 hover:text-zinc-100 disabled:opacity-50"
                >
                  <LogIn className="h-3.5 w-3.5" />
                  <span>{t(open ? "accounts.cancel" : "accounts.signIn")}</span>
                </button>
              )}
            </div>

            {justSignedIn === account.platform && signedIn && (
              <p role="status" className="mt-2 text-2xs leading-relaxed text-zinc-400">
                {t("accounts.signedIn", { store })}
              </p>
            )}

            {open && account.method === "window" && (
              <div
                data-account-window
                className="mt-3 space-y-2.5 border-t border-oled-border pt-3 text-2xs leading-relaxed text-zinc-400"
              >
                <p>{t("accounts.window.explain", { store })}</p>
                <p>
                  {t(KEPT_AFTER_WINDOW[account.platform] ?? "accounts.window.kept.cookies", {
                    store,
                  })}
                </p>
                <button
                  id={`account-open-window-${account.platform}`}
                  type="button"
                  disabled={windowOpenFor !== null}
                  onClick={() => void signInInWindow(account.platform)}
                  className="inline-flex items-center gap-1.5 rounded-lg bg-accent px-3 py-1.5 text-xs font-semibold text-zinc-950 transition-colors hover:bg-accent-hover disabled:opacity-50"
                >
                  <AppWindow className="h-3.5 w-3.5" />
                  <span>{t("accounts.window.open")}</span>
                </button>
                {windowOpenFor === account.platform && (
                  <p role="status" className="text-zinc-300">
                    {t("accounts.window.waiting", { store })}
                  </p>
                )}
                {!isRunningInTauri() && <p className="text-zinc-500">{t("accounts.previewNote")}</p>}
              </div>
            )}

            {open && account.method === "browser" && (
              <div
                data-account-browser
                className="mt-3 space-y-2.5 border-t border-oled-border pt-3 text-2xs leading-relaxed text-zinc-400"
              >
                <p>{t("accounts.browser.explain")}</p>
                <p>{t("accounts.browser.kept")}</p>
                <div className="flex flex-wrap items-center gap-2">
                  <button
                    id={`account-open-browser-${account.platform}`}
                    type="button"
                    disabled={windowOpenFor !== null}
                    onClick={() => void signInInWindow(account.platform, true)}
                    className="inline-flex items-center gap-1.5 rounded-lg bg-accent px-3 py-1.5 text-xs font-semibold text-zinc-950 transition-colors hover:bg-accent-hover disabled:opacity-50"
                  >
                    <Globe className="h-3.5 w-3.5" />
                    <span>{t("accounts.browser.open")}</span>
                  </button>
                  {windowOpenFor === account.platform && (
                    <button
                      id={`account-cancel-browser-${account.platform}`}
                      type="button"
                      onClick={() => void cancelStoreSignInBrowser().catch(() => {})}
                      className="rounded-lg border border-oled-border px-2.5 py-1.5 text-xs text-zinc-300 transition-colors hover:border-zinc-600 hover:text-zinc-100"
                    >
                      {t("accounts.cancel")}
                    </button>
                  )}
                </div>
                {windowOpenFor === account.platform && (
                  <p role="status" className="text-zinc-300">
                    {t("accounts.browser.waiting")}
                  </p>
                )}
                {!isRunningInTauri() && <p className="text-zinc-500">{t("accounts.previewNote")}</p>}
              </div>
            )}

            {open && account.method === "code" && (
              <ol className="mt-3 space-y-3 border-t border-oled-border pt-3 text-2xs leading-relaxed text-zinc-400">
                <li className="space-y-1.5">
                  <p>
                    <span className="font-semibold text-zinc-200">1.</span>{" "}
                    {t("accounts.step1", { store })}
                  </p>
                  <button
                    id={`account-open-page-${account.platform}`}
                    type="button"
                    onClick={() => void openStoreSignIn(account.platform).catch(failure)}
                    className="inline-flex items-center gap-1.5 rounded-lg bg-oled-elevated px-2.5 py-1.5 text-xs font-medium text-zinc-100 transition-colors hover:bg-oled-surface"
                  >
                    <ExternalLink className="h-3.5 w-3.5" />
                    <span>{t("accounts.openPage", { store })}</span>
                  </button>
                </li>
                <li className="space-y-1.5">
                  <label htmlFor={`account-code-${account.platform}`} className="block">
                    <span className="font-semibold text-zinc-200">2.</span>{" "}
                    {t(STEP_TWO[account.platform] ?? "accounts.step2.epic")}
                  </label>
                  <div className="flex gap-2">
                    <input
                      id={`account-code-${account.platform}`}
                      type="text"
                      value={pasted}
                      onChange={(e) => setPasted(e.target.value)}
                      onKeyDown={(e) => {
                        // Enter here signs in, when it can; it never saves the whole dialog
                        if (e.key === "Enter") {
                          e.preventDefault();
                          if (pasted.trim() && !busy) void connect(account.platform);
                        }
                      }}
                      placeholder={t("accounts.codePlaceholder")}
                      autoComplete="off"
                      spellCheck={false}
                      className="min-w-0 flex-1 rounded-md border border-oled-border bg-oled-bg px-2.5 py-1.5 font-mono text-xs text-zinc-100 placeholder-zinc-600 focus:border-accent/50 focus:outline-none"
                    />
                    <button
                      id={`account-connect-${account.platform}`}
                      type="button"
                      disabled={busy || !pasted.trim()}
                      onClick={() => void connect(account.platform)}
                      className="shrink-0 rounded-lg bg-accent px-3 py-1.5 text-xs font-semibold text-zinc-950 transition-colors hover:bg-accent-hover disabled:opacity-50"
                    >
                      {t(busy ? "accounts.connecting" : "accounts.connect")}
                    </button>
                  </div>
                  {!isRunningInTauri() && (
                    <p className="text-zinc-500">{t("accounts.previewNote")}</p>
                  )}
                </li>
              </ol>
            )}
          </div>
        );
      })}

      {notice && (
        <p
          role="status"
          data-account-notice
          className="select-text break-words text-2xs leading-relaxed text-amber-300"
        >
          {notice}
        </p>
      )}

      {error && (
        <p role="alert" className="select-text break-words text-2xs leading-relaxed text-red-300">
          {error}
        </p>
      )}
    </div>
  );
}
