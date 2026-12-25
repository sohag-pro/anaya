import { test } from "vitest";
import { render } from "vitest-browser-react";
import { combinations } from "@anaya/ui/gallery";
import { entries } from "../gallery/entries";
import { snapshot } from "./screenshot";

// One baseline per gallery entry, at its first combination and the default settings. The container is
// narrowed, so a small component is not lost in empty backdrop, and padded, so rings and shadows are not
// cut off.
// Map draws live OpenStreetMap tiles, which change and need the network, so it has no baseline. Its
// component tests use a blank tile instead.
const live = new Set(["Map"]);

test.each(
    entries
        .filter((entry) => !live.has(entry.name))
        .map((entry) => [entry.name, entry] as const),
)("%s matches its baseline", async (name, entry) => {
    const view = await render(
        <div style={{ padding: 16 }}>
            {entry.render(combinations(entry.options)[0]!)}
        </div>,
    );
    view.container.style.width = "600px";
    await snapshot(view, `${name}-default`);
});
