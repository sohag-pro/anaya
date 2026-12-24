import { useEffect, useState } from "react";
import { Head, router, usePage } from "@inertiajs/react";
import {
    Banner,
    Button,
    List,
    ListRow,
    Page,
    PageHeader,
    Section,
    Stack,
    StatusLabel,
    Text,
} from "@anaya/ui";
import { formatDate, formatRelative } from "@/lib/format";
import { pushState, turnOffPush, turnOnPush, type PushState } from "@/lib/push";
import { describeUserAgent } from "@/lib/userAgent";

interface Browser {
    id: number;
    label: string;
    createdAt: string;
    lastUsedAt: string | null;
}

interface Props {
    publicKey: string | null;
    browsers: Browser[];
    status: string | null;
    [key: string]: unknown;
}

const keep = { preserveScroll: true } as const;

export default function Notifications() {
    const { publicKey, browsers, status } = usePage<Props>().props;

    return (
        <Page width="readable">
            <Head title="Notifications" />
            <PageHeader title="Notifications" />
            <Stack gap="section">
                {status ? <Banner tone="success">{status}</Banner> : null}
                {publicKey ? (
                    <ThisBrowser publicKey={publicKey} />
                ) : (
                    <Banner
                        tone="info"
                        title="Notifications are off on this server"
                    >
                        Add a VAPID key pair to the server's environment to send
                        notifications. Run push:vapid to make one.
                    </Banner>
                )}
                <Browsers browsers={browsers} />
            </Stack>
        </Page>
    );
}

const stateCopy: Record<
    PushState,
    { label: string; tone: "success" | "neutral" | "warning"; help: string }
> = {
    on: {
        label: "On",
        tone: "success",
        help: "Alerts reach this browser even when Anaya is closed.",
    },
    off: {
        label: "Off",
        tone: "neutral",
        help: "Turn on to get alerts here even when Anaya is closed.",
    },
    denied: {
        label: "Blocked",
        tone: "warning",
        help: "The browser blocks notifications for this site. Allow them in its site settings, then reload.",
    },
    unsupported: {
        label: "Not available",
        tone: "neutral",
        help: "This browser has no web push. On iPhone and iPad, add Anaya to the Home Screen first.",
    },
};

function ThisBrowser({ publicKey }: { publicKey: string }) {
    const [state, setState] = useState<PushState | null>(null);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);

    useEffect(() => {
        void pushState().then(setState);
    }, []);

    const toggle = async () => {
        setError(null);
        setBusy(true);
        const result =
            state === "on" ? await turnOffPush() : await turnOnPush(publicKey);
        setBusy(false);
        setState(await pushState());
        if (!result.ok) return setError(result.message);
        router.reload({ only: ["browsers"] });
    };

    const copy = state ? stateCopy[state] : null;
    const canToggle = state === "on" || state === "off";

    return (
        <Section title="This browser">
            <Stack gap="md">
                {error ? <Banner tone="critical">{error}</Banner> : null}
                <List>
                    <ListRow
                        title={
                            copy ? (
                                <StatusLabel
                                    tone={copy.tone}
                                    label={copy.label}
                                />
                            ) : (
                                "Checking…"
                            )
                        }
                        subtitle={copy?.help}
                        trailing={
                            canToggle ? (
                                <Button
                                    variant={
                                        state === "on" ? "plain" : "primary"
                                    }
                                    isPending={busy}
                                    onPress={toggle}
                                >
                                    {state === "on" ? "Turn off" : "Turn on"}
                                </Button>
                            ) : null
                        }
                    />
                </List>
            </Stack>
        </Section>
    );
}

function Browsers({ browsers }: { browsers: Browser[] }) {
    if (browsers.length === 0) return null;

    return (
        <Section
            title="Browsers that get notifications"
            count={browsers.length}
        >
            <Stack gap="md">
                <List>
                    {browsers.map((browser) => (
                        <ListRow
                            key={browser.id}
                            title={describeUserAgent(browser.label)}
                            subtitle={
                                browser.lastUsedAt
                                    ? `Added ${formatDate(browser.createdAt)} · Last alert ${formatRelative(browser.lastUsedAt)}`
                                    : `Added ${formatDate(browser.createdAt)} · No alerts yet`
                            }
                            trailing={
                                <Button
                                    variant="plain"
                                    tone="critical"
                                    onPress={() =>
                                        router.delete(
                                            `/settings/notifications/browsers/${browser.id}`,
                                            keep,
                                        )
                                    }
                                >
                                    Remove
                                </Button>
                            }
                        />
                    ))}
                </List>
                <Stack gap="xs">
                    <Button
                        onPress={() =>
                            router.post(
                                "/settings/notifications/test",
                                {},
                                keep,
                            )
                        }
                    >
                        Send a test notification
                    </Button>
                    <Text variant="footnote" color="secondary">
                        A removed browser keeps its permission. It stops getting
                        alerts until you turn them on there again.
                    </Text>
                </Stack>
            </Stack>
        </Section>
    );
}
