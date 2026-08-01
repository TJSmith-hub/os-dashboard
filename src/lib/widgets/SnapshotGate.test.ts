import { describe, it, expect, afterEach } from "vitest";
import { mount, unmount, createRawSnippet, type Component, type Snippet } from "svelte";
import SnapshotGate from "./SnapshotGate.svelte";
import type { Snapshot } from "$lib/snapshots";

// `SnapshotGate` is a generic component whose only non-trivial branch is the
// `{@render children(...)}` call, so it can be mounted and inspected from a
// plain `.test.ts` file (no rune syntax needed here) using Svelte 5's
// `mount`/`unmount` plus `createRawSnippet` to stand in for the child
// snippet a real widget would supply.

type Payload = { value: number };

// `mount()` can't recover a generic component's type parameter from its
// props the way a template usage can, so it sees `children`/`snapshot` as
// `T = unknown` and rejects the `Payload`-typed values below. This cast
// re-states the exact prop contract `SnapshotGate` has for `T = Payload`
// (see the component's own `$props()` type) purely so `mount()` type-checks
// the props against it — it doesn't change what's exercised at runtime.
const Gate = SnapshotGate as unknown as Component<{
  widget: string;
  snapshot: Snapshot<Payload> | null;
  children: Snippet<[Payload]>;
}>;

let cleanups: (() => void)[] = [];

afterEach(() => {
  for (const cleanup of cleanups.splice(0)) cleanup();
});

function mountGate(snapshot: Snapshot<Payload> | null) {
  const target = document.createElement("div");
  document.body.appendChild(target);

  const children = createRawSnippet<[Payload]>((getData) => ({
    render: () => `<span class="child">value:${getData().value}</span>`,
  }));

  const instance = mount(Gate, {
    target,
    props: { widget: "system", snapshot, children },
  });

  cleanups.push(() => {
    unmount(instance);
    target.remove();
  });

  return target;
}

describe("SnapshotGate", () => {
  it("shows a waiting message when the snapshot is null", () => {
    mountGate(null);

    expect(document.body.textContent).toContain("waiting");
  });

  it("shows the envelope's message when the snapshot is unavailable", () => {
    mountGate({ status: "unavailable", message: "sensor offline" });

    expect(document.body.textContent).toContain("sensor offline");
  });

  it("renders the child snippet with the unwrapped data when ok", () => {
    mountGate({ status: "ok", data: { value: 42 } });

    expect(document.body.textContent).toContain("value:42");
  });
});
