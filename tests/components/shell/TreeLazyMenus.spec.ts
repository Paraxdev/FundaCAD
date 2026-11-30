import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { defineComponent, h, nextTick, ref, type Component } from "vue";
import { enableAutoUnmount, mount } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import Tree from "../../../src/components/ui/Tree.vue";
import TreeRow from "../../../src/components/shell/TreeRow.vue";
import TreeFolder from "../../../src/components/shell/TreeFolder.vue";
import { useContextMenuStore } from "../../../src/stores/contextMenu";

enableAutoUnmount(afterEach);
beforeEach(() => setActivePinia(createPinia()));

describe.each([
  { name: "row", component: TreeRow, props: { depth: 1 } },
  { name: "folder", component: TreeFolder, props: { depth: 0, count: 2, collapsed: true } },
])("lazy $name menus", ({ component, props }) => {
  it("builds nothing on mount or selection updates, and reads fresh state for pointer and keyboard opens", async () => {
    let label = "First action";
    const act = vi.fn();
    const extraMenu = vi.fn(() => [{ label, onClick: act }]);
    const selected = ref(false);
    const host = defineComponent({
      setup() {
        return () =>
          h(
            Tree as unknown as Component,
            { label: "Items", items: [{ key: "k", label: "Plate", level: 1 }] },
            {
              default: () =>
                h(component as Component, {
                  ...props,
                  treeKey: "k",
                  label: "Plate",
                  icon: "body",
                  selected: selected.value,
                  extraMenu,
                }),
            },
          );
      },
    });
    const w = mount(host, { attachTo: document.body });
    selected.value = true;
    await nextTick();
    expect(extraMenu).not.toHaveBeenCalled();

    const menu = useContextMenuStore();
    await w.get("[role=treeitem]").trigger("contextmenu");
    expect(extraMenu).toHaveBeenCalledTimes(1);
    expect(menu.items.map((i) => i.label)).toEqual(["First action"]);
    menu.items[0]!.onClick?.();
    expect(act).toHaveBeenCalledTimes(1);

    label = "Updated action";
    // Tree's capture listener must be older than the dispatched key event.
    await new Promise((r) => setTimeout(r, 2));
    await w.get("[role=treeitem]").trigger("keydown", { key: "F10", shiftKey: true });
    expect(extraMenu).toHaveBeenCalledTimes(2);
    expect(menu.items.map((i) => i.label)).toEqual(["Updated action"]);
  });
});
