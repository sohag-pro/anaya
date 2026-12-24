// Web push in the browser: the service worker, the permission prompt and the subscription the
// server sends notifications to.
import { sendJson, type JsonResult } from "./http";

export type PushState = "unsupported" | "denied" | "off" | "on";

export function pushSupported(): boolean {
    return (
        typeof window !== "undefined" &&
        "serviceWorker" in navigator &&
        "PushManager" in window &&
        "Notification" in window
    );
}

/** Registers the worker that shows notifications and the offline page. Safe to call on every load. */
export function registerServiceWorker(): Promise<
    ServiceWorkerRegistration | undefined
> {
    if (typeof navigator === "undefined" || !("serviceWorker" in navigator))
        return Promise.resolve(undefined);
    return navigator.serviceWorker.register("/sw.js").catch(() => undefined);
}

async function subscription(): Promise<PushSubscription | null> {
    const registration = await navigator.serviceWorker.ready;
    return registration.pushManager.getSubscription();
}

export async function pushState(): Promise<PushState> {
    if (!pushSupported()) return "unsupported";
    if (Notification.permission === "denied") return "denied";
    return (await subscription()) ? "on" : "off";
}

function decodeKey(base64url: string): Uint8Array<ArrayBuffer> {
    const base64 = base64url.replace(/-/g, "+").replace(/_/g, "/");
    const raw = atob(base64 + "=".repeat((4 - (base64.length % 4)) % 4));
    return Uint8Array.from(raw, (char) => char.charCodeAt(0));
}

/** Asks for permission, subscribes this browser and saves the subscription on the server. */
export async function turnOnPush(
    publicKey: string,
): Promise<JsonResult<unknown>> {
    await registerServiceWorker();
    const permission = await Notification.requestPermission();
    if (permission !== "granted") {
        return {
            ok: false,
            message:
                "Notifications are blocked for this site. Allow them in the browser settings.",
        };
    }
    try {
        const registration = await navigator.serviceWorker.ready;
        const current =
            (await registration.pushManager.getSubscription()) ??
            (await registration.pushManager.subscribe({
                userVisibleOnly: true,
                applicationServerKey: decodeKey(publicKey),
            }));
        return await sendJson("POST", "/push/subscriptions", current.toJSON());
    } catch {
        return {
            ok: false,
            message: "This browser could not turn on notifications.",
        };
    }
}

/** Unsubscribes this browser and tells the server to forget it. */
export async function turnOffPush(): Promise<JsonResult<unknown>> {
    const current = await subscription();
    if (!current) return { ok: true, data: null };
    const endpoint = current.endpoint;
    await current.unsubscribe();
    return sendJson("DELETE", "/push/subscriptions", { endpoint });
}
