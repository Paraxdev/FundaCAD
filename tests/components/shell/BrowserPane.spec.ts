// The Browser tree as a function of state.
//
// Two things this is here to catch, both invisible to a happy-path smoke test:
//
//   1. A computed that stopped propagating. store.document keeps the SAME object
//      identity across an in-place mutate(), so a panel derived through an
//      intermediate computed freezes on every edit while still waking on
//      undo/load (see app/useDoc.ts). The test edits in place, deliberately
//      preserving identity, and asserts the rows moved.
//   2. Double-escaping. The innerHTML version needed an esc() on every
//      document-sourced label; interpolation escapes on its own, so a leftover
//      esc() would render a STEP product called "Bracket & Plate" as
//      "Bracket &amp; Plate", a bug you only see with the right file open.
//
// Nothing measurement-driven is asserted: happy-dom implements no layout, so
// paddingLeft is readable as an inline style but getComputedStyle/offsetWidth
// are not meaningful. Indentation as a rendered VALUE is checked; indentation as
// pixels stays e2e territory (e2e/assembly_tree_e2e.cjs).

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { nextTick, ref } from "vue";
import { mount, type VueWrapper } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import BrowserPane from "../../../src/components/shell/BrowserPane.vue";
import TreeRow from "../../../src/components/shell/TreeRow.vue";
import Select from "../../../src/components/ui/Select.vue";
import { useToastStore } from "../../../src/stores/toasts";
import { useShellStore } from "../../../src/stores/shell";
import { ENGINE } from "../../../src/app/engineKey";
import { createSelection } from "../../../src/app/selection";
import { contribute, resetContributions } from "../../../src/plugins/contrib";
import { setBrowserFilter } from "../../../src/ui/browserFilter";
import { contextMenu, type CtxItem } from "../../../src/ui/menu";
import { announce } from "../../../src/ui/announce";
import { useBrowserStore } from "../../../src/stores/browser";
import { awaitTreePick, resetTreePicks, treePickWaiting, type TreePick } from "../../../src/ui/treePick";
import {
  descendantsOf,
  type ElementDef,
  freshElementName,
  reparented,
  withElementRemoved,
} from "../../../src/document/elements";
import { setLanguage } from "../../../src/i18n";
import de from "../../../src/i18n/locales/de.json";
import type { MaterialDef } from "../../../src/document/materials";
import type { Engine } from "../../../src/app/engine";
import type { CadDocument, Feature } from "../../../src/types";

// The menu is read, not drawn: what matters is which rows a menu entry acts on.
vi.mock("../../../src/ui/menu", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../../src/ui/menu")>()),
  contextMenu: vi.fn(),
}));

vi.mock("../../../src/ui/announce", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../../src/ui/announce")>()),
  announce: vi.fn(),
}));

const DATUM_DEF = { origin: [0, 0, 5], normal: [0, 0, 1], xdir: [1, 0, 0] } as const;

/** The narrowest engine BrowserPane actually touches. The document is a plain
 *  raw object mutated in place, exactly as DocumentStore.mutate() leaves it. */
function makeEngine(doc: CadDocument, bodies: { id: string; name: string; nodeRef?: string }[] = []) {
  const docVersion = ref(0);
  const buildVersion = ref(0);
  const hidden = new Set<string>();
  const hiddenSketches = new Set<string>();
  const suppressed = new Set<string>();
  const removed: string[][] = [];
  const removedBodies: string[][] = [];
  const lit: unknown[] = [];
  const planeWrites: Map<string, boolean>[] = [];
  /** Every batched body visibility write, to count re-renders by. */
  const bodyWrites: Map<string, boolean>[] = [];
  let selectedBodies: string[] = [];
  const slots = new Map<string, number>();
  // Elements are a display overlay in the real store, not part of the document
  // object, so the fake keeps them the same way. The PURE half is imported
  // rather than reimplemented: a fake that disagreed with document/elements.ts
  // about what a delete does would pass while the panel was broken.
  let elements: ElementDef[] = [];
  const bodyElement = new Map<string, string>();
  // Materials, likewise a display overlay. The panel reads three of them: the
  // library for the "Material" submenu, the raw id to grey out the current row,
  // and the resolved material for the row's colour chip.
  let materials: MaterialDef[] = [];
  const bodyMaterial = new Map<string, string>();
  const store = {
    get materialLibrary() {
      return materials;
    },
    bodyMaterialId: (id: string) => bodyMaterial.get(id),
    bodyMaterialOf: (id: string) => {
      const held = bodyMaterial.get(id);
      return held ? materials.find((m) => m.id === held) : undefined;
    },
    addMaterial(m: Partial<MaterialDef>) {
      const def: MaterialDef = {
        id: m.id ?? `m${materials.length + 1}`,
        name: m.name ?? "M",
        color: m.color ?? "#808080",
      };
      materials = [...materials, def];
      buildVersion.value++;
      return def.id;
    },
    setBodiesMaterial(ids: Iterable<string>, material: string | null) {
      for (const id of ids) {
        if (material === null) bodyMaterial.delete(id);
        else bodyMaterial.set(id, material);
      }
      buildVersion.value++;
    },
    importColorSource: (_id: string) => "bodies" as const,
    setImportColorSource() {},
    get bodyElements() {
      return elements;
    },
    bodyElementOf: (id: string) => bodyElement.get(id),
    bodyElementMap: () => bodyElement,
    elementSubtree: (id: string) => descendantsOf(elements, id),
    addElement(name?: string, parent: string | null = null) {
      const id = `e${elements.length + 1}`;
      elements = [...elements, { id, name: name ?? freshElementName(elements, parent), ...(parent ? { parent } : {}) }];
      buildVersion.value++;
      return id;
    },
    renameElement(id: string, name: string) {
      elements = elements.map((e) => (e.id === id ? { ...e, name } : e));
      buildVersion.value++;
    },
    removeElement(id: string) {
      const { elements: next, movedTo } = withElementRemoved(elements, id);
      elements = next;
      for (const [body, held] of [...bodyElement]) {
        if (held !== id) continue;
        if (movedTo === null) bodyElement.delete(body);
        else bodyElement.set(body, movedTo);
      }
      buildVersion.value++;
    },
    setElementParent(id: string, parent: string | null) {
      elements = reparented(elements, id, parent);
      buildVersion.value++;
    },
    setBodiesElement(ids: Iterable<string>, element: string | null) {
      for (const id of ids) {
        if (element === null) bodyElement.delete(id);
        else bodyElement.set(id, element);
      }
      buildVersion.value++;
    },
    get document() {
      return doc;
    },
    buildState: {
      building: false,
      errorFeatureId: null as string | null,
      result: { mesh: { positions: bodies.length ? [0] : [] }, bodies },
    },
    colorPalette: [{ name: "Slot 1", color: "#ff0000" }],
    isPlaneVisible: () => true,
    isSuppressed: (id: string) => suppressed.has(id),
    isBodyVisible: (id: string) => !hidden.has(id),
    setBodiesVisibility: (vis: Map<string, boolean>) => {
      bodyWrites.push(new Map(vis));
      for (const [id, v] of vis) v ? hidden.delete(id) : hidden.add(id);
      buildVersion.value++;
    },
    moveFeature: (id: string, to: number) => {
      const f = doc.features.find((x) => x.id === id)!;
      doc.features.splice(doc.features.indexOf(f), 1);
      doc.features.splice(to, 0, f);
      docVersion.value++;
    },
    removeBodies: (ids: readonly string[]) => {
      removedBodies.push([...ids]);
    },
    removeFeatures: (ids: string[]) => {
      removed.push([...ids]);
      doc.features = doc.features.filter((f) => !ids.includes(f.id));
      docVersion.value++;
    },
    setPlanesVisibility: (changes: Map<string, boolean>) => {
      planeWrites.push(new Map(changes));
    },
    setSketchVisibility: (id: string, v: boolean) => {
      v ? hiddenSketches.delete(id) : hiddenSketches.add(id);
    },
    bodyName: () => undefined,
    bodyColorSlot: (id: string) => slots.get(id),
    setBodyColorSlot: (id: string, slot: number | null) => {
      if (slot == null) slots.delete(id);
      else slots.set(id, slot);
      buildVersion.value++;
    },
  };
  return {
    docVersion,
    buildVersion,
    store,
    bodyWrites,
    removed,
    removedBodies,
    lit,
    planeWrites,
    suppressed,
    isSketchVisible: (id: string) => !hiddenSketches.has(id),
    /** Edit in place, identity is preserved on purpose. */
    edit(fn: (d: CadDocument) => void) {
      fn(doc);
      docVersion.value++;
    },
    engine: {
      store,
      bridge: { docVersion, buildVersion },
      isSketchVisible: (id: string) => !hiddenSketches.has(id),
      sketch: { active: false, enter: vi.fn() },
      toolOwnsScreen: () => false,
      setStatus: vi.fn(),
      datumPlaneDef: () => DATUM_DEF,
      overlay: { update: () => {} },
      viewport: {
        getSelectedBodies: () => [...selectedBodies],
        setSelectedBodies: (ids: string[]) => {
          selectedBodies = [...ids];
        },
      },
      ...createSelection({ viewport: { highlightDatum: (id: unknown) => lit.push(id) } } as unknown as Engine),
      editFeature: () => {},
      syncDatumPlanes: () => {},
    } as unknown as Engine,
  };
}

function render(fake: ReturnType<typeof makeEngine>): VueWrapper {
  return mount(BrowserPane, {
    global: { provide: { [ENGINE as symbol]: fake.engine } },
  });
}

/** A section a plugin might contribute, as the panel sees it: a component with
 *  one recognisable row in it.
 *
 *  A stand-in rather than the real palette panel, deliberately. What is being
 *  checked here is that the PANEL places a contributed section, hides it with
 *  the filter it named, and forgets it when the contribution goes, none of
 *  which is about what any particular section draws. The palette's own
 *  behaviour is tested against the palette, in tests/plugins/. */
const MarkerSection = {
  name: "MarkerSection",
  template: `<div class="tree-folder"><span class="marker">Contributed</span></div>`,
};

afterEach(() => {
  delete (window as unknown as Record<string, unknown>)["__TAURI_INTERNALS__"];
  resetContributions();
  // The chosen filter is module state in ui/browserFilter.ts, not per-component
  // and not per-test, so a case that narrows the tree leaves it narrowed for
  // every case after it. That was survivable while the cases that changed it
  // happened to end on a wide filter; it is not something to keep relying on.
  setBrowserFilter("all");
  resetTreePicks();
  vi.useRealTimers();
});

/** Every folder head and row in document order, as [class, label]. */
function panel(w: VueWrapper) {
  return w.findAll(".tree-folder, .feature-row").map((el) => ({
    kind: el.classes("tree-folder") ? "folder" : "row",
    text: el.find(".tree-label").exists() ? el.find(".tree-label").text() : el.text(),
  }));
}

/** A folder head by its label. The palette head deliberately carries no
 *  .tree-label (the e2e panel dump reads that), so guard the lookup. */
function folderNamed(w: VueWrapper, label: string) {
  return w.findAll(".tree-folder").find((el) => {
    const l = el.find(".tree-label");
    return l.exists() && l.text() === label;
  });
}

/** Which icon a row's caret / eye is currently wearing.
 *
 *  These used to be `.text()` against a Unicode glyph. They are <svg> now, and
 *  an <svg> has no text content at all, so the assertion moves to the
 *  `data-icon` name Icon.vue stamps on every mark it draws, which is both
 *  readable in a failure message and independent of which icon pack is active. */
const iconIn = (el: ReturnType<typeof folderNamed>, sel: string) => el?.find(`${sel} svg`).attributes("data-icon");
const caretName = (el: ReturnType<typeof folderNamed>) => iconIn(el, ".tree-caret");
const eyeName = (el: ReturnType<typeof folderNamed>) => iconIn(el, ".tree-eye");

type Found = NonNullable<ReturnType<typeof folderNamed>>;

/** A row by its label. */
function rowNamed(w: VueWrapper, label: string): Found {
  const row = w.findAll(".feature-row").find((el) => el.find(".tree-label").text() === label);
  if (!row) throw new Error(`no row "${label}"`);
  return row;
}

/** Press an eye the way a mouse does: the press acts, then the click that
 *  follows must not act a second time. */
async function clickEye(el: Found, init: PointerEventInit = {}) {
  const eye = el.find(".tree-eye");
  await eye.trigger("pointerdown", { button: 0, ...init });
  window.dispatchEvent(new Event("pointerup"));
  // detail 1, as a real pointer's click carries: a click with detail 0 is the
  // keyboard's, and toggles on its own (see the test for it below)
  await eye.trigger("click", { detail: 1 });
  await nextTick();
}

/** Press an eye and keep the button down. */
async function pressEye(el: Found, init: PointerEventInit = {}) {
  await el.find(".tree-eye").trigger("pointerdown", { button: 0, ...init });
}

const sketch = (id: string, name?: string): Feature =>
  ({ id, type: "sketch", plane: "XY", entities: [], ...(name ? { name } : {}) }) as Feature;

const IMPORT = (nodes: { name: string; parent: number | null }[]): Feature =>
  ({ id: "imp1", type: "import", format: "step", geom: "", nodes }) as unknown as Feature;

describe("BrowserPane", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
  });

  it("is a complementary region named by its Items heading", () => {
    const w = render(makeEngine({ parameters: {}, features: [] }));
    const aside = w.get("aside#browser");
    const h = w.get("h2.float-card-title");
    expect(h.text()).toBe("Items");
    expect(aside.attributes("aria-labelledby")).toBe(h.attributes("id"));
  });

  it("does not build body menus during renders, and resolves contributions and materials when opened", async () => {
    const fake = makeEngine({ parameters: {}, features: [] }, [{ id: "b1", name: "Plate" }]);
    const bodyMenu = vi.fn(() => [{ label: "Plugin action" }]);
    const off = contribute("Lazy.Menu", { bodyMenu });
    const w = render(fake);
    try {
      fake.store.addMaterial({ name: "Steel", color: "#808080" });
      useBrowserStore().bumpView();
      await nextTick();
      expect(bodyMenu).not.toHaveBeenCalled();

      await rowNamed(w, "Plate").trigger("contextmenu");
      expect(bodyMenu).toHaveBeenCalledExactlyOnceWith("b1");
      const items = vi.mocked(contextMenu).mock.calls.at(-1)![2] as CtxItem[];
      expect(items.some((i) => i.label === "Plugin action")).toBe(true);
      const material = items.find((i) => i.label === "Material")!;
      material.children!.find((i) => i.label === "Steel")!.onClick!();
      expect(fake.store.bodyMaterialOf("b1")?.name).toBe("Steel");

      off();
      await nextTick();
      await rowNamed(w, "Plate").trigger("contextmenu");
      const fresh = vi.mocked(contextMenu).mock.calls.at(-1)![2] as CtxItem[];
      expect(fresh.some((i) => i.label === "Plugin action")).toBe(false);
      expect(bodyMenu).toHaveBeenCalledTimes(1);
    } finally {
      w.unmount();
    }
  });

  it.each([
    ["Sketches", sketch("s1", "Base")],
    ["Planes", { id: "p1", type: "datumPlane", plane: "XY", offset: 1, name: "Base" } as Feature],
    ["Datums", { id: "a1", type: "datumAxis", origin: [0, 0, 0], dir: [0, 0, 1], name: "Base" } as Feature],
  ])("keeps the %s count current without resolving collapsed child rows", async (section, feature) => {
    useBrowserStore().toggle(`f:${section}`);
    const fake = makeEngine({ parameters: {}, features: [feature] });
    const suppressed = vi.spyOn(fake.store, "isSuppressed");
    const w = render(fake);
    try {
      expect(folderNamed(w, section)!.get(".tree-count").text()).toBe("1");
      expect(suppressed).not.toHaveBeenCalled();
      fake.edit((doc) => doc.features.push({ ...feature, id: "second", name: "Second" } as Feature));
      await nextTick();
      expect(folderNamed(w, section)!.get(".tree-count").text()).toBe("2");
      expect(suppressed).not.toHaveBeenCalled();

      await folderNamed(w, section)!.get(".tree-caret").trigger("click");
      expect(rowNamed(w, "Base").exists()).toBe(true);
      expect(rowNamed(w, "Second").exists()).toBe(true);
      expect(suppressed).toHaveBeenCalledWith(feature.id);
      expect(suppressed).toHaveBeenCalledWith("second");
    } finally {
      w.unmount();
    }
  });

  it("does not walk the body tree until Bodies expands", async () => {
    useBrowserStore().toggle("f:Bodies");
    const fake = makeEngine({ parameters: {}, features: [] }, [{ id: "b1", name: "Plate" }]);
    const tree = vi.spyOn(fake.store, "bodyElementMap");
    const w = render(fake);
    try {
      expect(folderNamed(w, "Bodies")!.get(".tree-count").text()).toBe("1");
      expect(tree).not.toHaveBeenCalled();
      await folderNamed(w, "Bodies")!.get(".tree-caret").trigger("click");
      expect(rowNamed(w, "Plate").exists()).toBe(true);
      expect(tree).toHaveBeenCalledTimes(1);
    } finally {
      w.unmount();
    }
  });

  describe("tabs", () => {
    const mounted: VueWrapper[] = [];
    const withList = (fake: ReturnType<typeof makeEngine>) => {
      const w = mount(BrowserPane, {
        global: {
          provide: { [ENGINE as symbol]: fake.engine },
          stubs: { GeometryList: { template: '<div class="stub-list"></div>' } },
        },
      });
      mounted.push(w);
      return w;
    };
    // A pane left mounted hears the next test's filter change and draws the real list, the stub lasts one mount.
    afterEach(() => mounted.splice(0).forEach((w) => w.unmount()));
    const tabs = (w: VueWrapper) => w.findAll("[role=tab]");
    const tabState = (w: VueWrapper) =>
      tabs(w).map((t) => [t.text(), t.attributes("aria-selected"), t.attributes("tabindex")]);
    const empty = (): CadDocument => ({ parameters: {}, features: [] });

    it("sits Items and Geometry under the heading, on Items at first", () => {
      const w = withList(makeEngine(empty()));
      expect(w.get("[role=tablist]").attributes("aria-label")).toBe("Items pages");
      expect(tabState(w)).toEqual([
        ["Items", "true", "0"],
        ["Geometry", "false", "-1"],
      ]);
      const kids = [...w.get("aside#browser").element.children].map((c) => c.getAttribute("role") ?? c.className);
      expect(kids).toEqual(["float-card-head", "tablist", "tabpanel", "float-card-foot"]);
      expect(w.find(".stub-list").exists()).toBe(false);
    });

    it("keeps the tree alive while Geometry shows, and only then mounts the list", async () => {
      const w = withList(makeEngine(empty()));
      const tree = w.get("[role=tree]").element;
      await tabs(w)[1]!.trigger("click");
      expect(tabState(w).map((t) => t[1])).toEqual(["false", "true"]);
      expect(w.get("[role=tree]").element).toBe(tree);
      expect((w.findAll("[role=tabpanel]")[0]!.element as HTMLElement).style.display).toBe("none");
      const list = w.get(".stub-list");
      expect(list.attributes("role")).toBe("tabpanel");
      expect(list.attributes("aria-labelledby")).toBe(tabs(w)[1]!.attributes("id"));
      expect(tabs(w)[1]!.attributes("aria-controls")).toBe(list.attributes("id"));

      await tabs(w)[0]!.trigger("click");
      expect(w.find(".stub-list").exists()).toBe(false);
      expect((w.get("[role=tabpanel]").element as HTMLElement).style.display).toBe("");
    });

    it("goes back to Items for a rename asked from elsewhere, and the field takes focus there", async () => {
      const fake = makeEngine({ parameters: {}, features: [sketch("s1")] }, [{ id: "b1", name: "Body1" }]);
      const w = mount(BrowserPane, {
        global: {
          provide: { [ENGINE as symbol]: fake.engine },
          stubs: { GeometryList: { template: '<div class="stub-list"></div>' } },
        },
        attachTo: document.body,
      });
      mounted.push(w);
      await tabs(w)[1]!.trigger("click");
      useBrowserStore().beginRename("b1");
      for (let i = 0; i < 4; i++) await nextTick();
      expect(tabState(w).map((t) => t[1])).toEqual(["true", "false"]);
      const field = document.activeElement as HTMLInputElement;
      expect([field.tagName, field.value]).toEqual(["INPUT", "Body1"]);
      const page = field.closest<HTMLElement>("[role=tabpanel]")!;
      expect([page.style.display, page.getAttribute("aria-labelledby")]).toEqual(["", tabs(w)[0]!.attributes("id")]);
    });

    it("stays on Geometry when the pane closes and opens again", async () => {
      const fake = makeEngine(empty());
      const first = withList(fake);
      await tabs(first)[1]!.trigger("click");
      mounted.pop()!.unmount();
      const second = withList(fake);
      expect(tabState(second).map((t) => t[1])).toEqual(["false", "true"]);
      expect(second.find(".stub-list").exists()).toBe(true);
    });
  });

  // --- elements: the user's own folders over the bodies --------------------

  it("draws an element as a folder, with the bodies filed into it under it", async () => {
    const fake = makeEngine({ parameters: {}, features: [] }, [
      { id: "body1", name: "Bracket" },
      { id: "body2", name: "Plate" },
    ]);
    const w = render(fake);
    // the control: with no element, both bodies are top-level rows
    expect(
      panel(w)
        .filter((r) => r.kind === "row")
        .map((r) => r.text),
    ).toEqual(expect.arrayContaining(["Bracket", "Plate"]));
    expect(folderNamed(w, "Rig")).toBeUndefined();

    const rig = fake.store.addElement("Rig");
    fake.store.setBodiesElement(["body1"], rig);
    await nextTick();

    expect(folderNamed(w, "Rig")).toBeDefined();
    const rows = panel(w);
    // an element head is emitted, and the filed body sits inside it (which is
    // to say: after the head, and before the body that was left alone)
    const at = (t: string) => rows.findIndex((r) => r.text === t);
    expect(at("Rig")).toBeGreaterThan(-1);
    expect(at("Bracket")).toBeGreaterThan(at("Rig"));
    expect(at("Plate")).toBeGreaterThan(at("Bracket"));
  });

  it("marks each body row and element head with its id", async () => {
    const fake = makeEngine({ parameters: {}, features: [] }, [{ id: "body1", name: "Bracket" }]);
    const w = render(fake);
    const rig = fake.store.addElement("Rig");
    await nextTick();
    expect(rowNamed(w, "Bracket").attributes("data-id")).toBe("body1");
    expect(folderNamed(w, "Rig")!.attributes("data-id")).toBe(rig);
    expect(folderNamed(w, "Rig")!.attributes("data-key")).toBe(`e:${rig}`);
    expect(rowNamed(w, "Bracket").find(".tree-eye").attributes("data-visible")).toBe("true");
  });

  it("keeps an element that holds nothing, so it can be filled afterwards", async () => {
    const fake = makeEngine({ parameters: {}, features: [] }, [{ id: "body1", name: "Bracket" }]);
    const w = render(fake);
    fake.store.addElement("Empty");
    await nextTick();
    const head = folderNamed(w, "Empty");
    expect(head).toBeDefined();
    // and it says so: no count badge, rather than a stale one
    expect(head!.find(".tree-count").text()).toBe("");
  });

  it("hides every body under an element from its eye, one batched write", async () => {
    const fake = makeEngine({ parameters: {}, features: [] }, [
      { id: "body1", name: "A" },
      { id: "body2", name: "B" },
    ]);
    const w = render(fake);
    const rig = fake.store.addElement("Rig");
    fake.store.setBodiesElement(["body1", "body2"], rig);
    await nextTick();

    expect(eyeName(folderNamed(w, "Rig"))).toBe("visible");
    await clickEye(folderNamed(w, "Rig")!);
    expect(fake.store.isBodyVisible("body1")).toBe(false);
    expect(fake.store.isBodyVisible("body2")).toBe(false);
    await nextTick();
    expect(eyeName(folderNamed(w, "Rig"))).toBe("hidden");
    expect(folderNamed(w, "Rig")!.find(".tree-eye").attributes("aria-label")).toBe("Show Rig");
  });

  it("takes a body dragged onto an element head into it, and back out on the Bodies head", async () => {
    const fake = makeEngine({ parameters: {}, features: [] }, [{ id: "body1", name: "Bracket" }]);
    const w = render(fake);
    const rig = fake.store.addElement("Rig");
    await nextTick();

    const row = w.findAll(".feature-row").find((el) => el.text().includes("Bracket"))!;
    await row.trigger("dragstart");
    await folderNamed(w, "Rig")!.trigger("dragover");
    await folderNamed(w, "Rig")!.trigger("drop");
    expect(fake.store.bodyElementOf("body1")).toBe(rig);

    await nextTick();
    const back = w.findAll(".feature-row").find((el) => el.text().includes("Bracket"))!;
    await back.trigger("dragstart");
    await folderNamed(w, "Bodies")!.trigger("drop");
    expect(fake.store.bodyElementOf("body1")).toBeUndefined();
  });

  it("toggles an eye clicked with no pointer behind it, and dims a hidden row's label", async () => {
    const fake = makeEngine({ parameters: {}, features: [] }, [{ id: "body1", name: "Bracket" }]);
    const w = render(fake);
    await nextTick();

    // the keyboard, a screen reader or element.click(): no pointerdown, detail 0
    await rowNamed(w, "Bracket").find(".tree-eye").trigger("click");
    await nextTick();
    expect(fake.store.isBodyVisible("body1")).toBe(false);
    expect(rowNamed(w, "Bracket").find(".tree-label").attributes("style") ?? "").toContain("--text-mute");

    // the control: a pointer's own click after its press does not toggle again
    await clickEye(rowNamed(w, "Bracket"));
    expect(fake.store.isBodyVisible("body1")).toBe(true);
  });

  it("groups a body dropped onto another body, into the target's element when it has one", async () => {
    const fake = makeEngine({ parameters: {}, features: [] }, [
      { id: "body1", name: "Bracket" },
      { id: "body2", name: "Plate" },
      { id: "body3", name: "Screw" },
    ]);
    const w = render(fake);
    await nextTick();

    // a lone target: both bodies land together in a fresh element
    await rowNamed(w, "Bracket").trigger("dragstart");
    await rowNamed(w, "Plate").trigger("dragover");
    await rowNamed(w, "Plate").trigger("drop");
    const made = fake.store.bodyElementOf("body2");
    expect(made).toBeDefined();
    expect(fake.store.bodyElementOf("body1")).toBe(made);

    // a target already in an element: the dropped body joins that one
    await nextTick();
    await rowNamed(w, "Screw").trigger("dragstart");
    await rowNamed(w, "Plate").trigger("drop");
    expect(fake.store.bodyElementOf("body3")).toBe(made);
    expect(fake.store.bodyElements).toHaveLength(1);

    // the control: a body dropped onto itself does nothing
    await nextTick();
    await rowNamed(w, "Screw").trigger("dragstart");
    await rowNamed(w, "Screw").trigger("drop");
    expect(fake.store.bodyElements).toHaveLength(1);
  });

  it("refuses a drop that would bury an element inside its own child", async () => {
    const fake = makeEngine({ parameters: {}, features: [] }, []);
    const w = render(fake);
    const rig = fake.store.addElement("Rig");
    const motor = fake.store.addElement("Motor", rig);
    await nextTick();

    await folderNamed(w, "Rig")!.trigger("dragstart");
    await folderNamed(w, "Motor")!.trigger("drop");
    expect(fake.store.bodyElements.find((e) => e.id === rig)!.parent).toBeUndefined();

    // the control: the same gesture the other way round is taken
    await folderNamed(w, "Motor")!.trigger("dragstart");
    await folderNamed(w, "Bodies")!.trigger("drop");
    expect(fake.store.bodyElements.find((e) => e.id === motor)!.parent).toBeUndefined();
    expect(fake.store.bodyElements.map((e) => e.id)).toEqual([rig, motor]);
  });

  it("gives an assembly node no rename and no menu, an element both", async () => {
    // Two levels, so "Robot" is a genuine folder: a product owning ONE body and
    // no children is drawn as that body's row instead of a head wrapping it.
    const fake = makeEngine(
      {
        parameters: {},
        features: [
          IMPORT([
            { name: "Robot", parent: null },
            { name: "MCU", parent: 0 },
          ]),
        ],
      },
      [
        { id: "body1", name: "MCU", nodeRef: "imp1/1" },
        { id: "body2", name: "Loose" },
      ],
    );
    const w = render(fake);
    fake.store.addElement("Rig");
    await nextTick();

    // An element head is draggable (it can be filed somewhere itself); an
    // imported product is a fact about a file and is not.
    expect(folderNamed(w, "Rig")!.attributes("draggable")).toBe("true");
    expect(folderNamed(w, "Robot")!.attributes("draggable")).toBe("false");
  });

  it("renders the built-in folders and the sketches in the document", () => {
    const fake = makeEngine({ parameters: {}, features: [sketch("s1")] });
    const rows = panel(render(fake));

    // Bodies is always emitted, even empty, it carries the "No bodies yet"
    // state, exactly as before.
    expect(rows.filter((r) => r.kind === "folder").map((r) => r.text)).toEqual(["Origin", "Bodies", "Sketches"]);
    expect(rows.some((r) => r.kind === "row" && r.text === "Sketch1")).toBe(true);
    // three base planes, click one to start a sketch on it
    expect(rows.filter((r) => r.kind === "row" && r.text.endsWith(" plane"))).toHaveLength(3);
  });

  it("follows an IN-PLACE document edit that preserves object identity", async () => {
    const fake = makeEngine({ parameters: {}, features: [sketch("s1")] });
    const w = render(fake);
    expect(panel(w).some((r) => r.text === "Sketch1")).toBe(true);

    // The regression: the panel keeps painting "Sketch1" forever because the
    // document object it derived from is === the one it saw last time.
    fake.edit((d) => {
      d.features.push(sketch("s2", "Base"));
    });
    await nextTick();

    expect(panel(w).some((r) => r.text === "Base")).toBe(true);
  });

  it("shows a renamed sketch under its new name", async () => {
    const fake = makeEngine({ parameters: {}, features: [sketch("s1", "Old")] });
    const w = render(fake);
    expect(panel(w).some((r) => r.text === "Old")).toBe(true);

    fake.edit((d) => {
      (d.features[0] as { name?: string }).name = "New";
    });
    await nextTick();

    expect(panel(w).map((r) => r.text)).toContain("New");
    expect(panel(w).map((r) => r.text)).not.toContain("Old");
  });

  it("says a failed row in words and gives each eye its shown state, not only colour and icon", async () => {
    const fake = makeEngine({ parameters: {}, features: [sketch("s1", "Base"), sketch("s2", "Lid")] }, [
      { id: "body1", name: "Bracket" },
    ]);
    fake.store.buildState.errorFeatureId = "s1";
    const w = render(fake);
    expect(rowNamed(w, "Base").find(".tree-state").text()).toBe("failed");
    expect(rowNamed(w, "Lid").find(".tree-state").exists()).toBe(false);
    const eye = () => rowNamed(w, "Bracket").find(".tree-eye");
    expect(eye().attributes("aria-label")).toBe("Hide Bracket");
    await clickEye(rowNamed(w, "Bracket"));
    expect([eye().attributes("aria-label"), rowNamed(w, "Bracket").find(".tree-state").text()]).toEqual([
      "Show Bracket",
      "hidden",
    ]);
  });

  it("starts assembly nodes COLLAPSED and expands them on click", async () => {
    const fake = makeEngine(
      {
        parameters: {},
        features: [
          IMPORT([
            { name: "Robot", parent: null },
            { name: "MCU", parent: 0 },
            { name: "Board", parent: 0 },
          ]),
        ],
      },
      [
        { id: "b1", name: "MCU", nodeRef: "imp1/1" },
        { id: "b2", name: "Board", nodeRef: "imp1/2" },
      ],
    );
    const w = render(fake);

    const robot = folderNamed(w, "Robot");
    expect(robot).toBeDefined();
    // a 3,000-part import must not paint 3,000 rows on arrival
    expect(caretName(robot!)).toBe("caretRight");
    expect(panel(w).some((r) => r.text === "MCU")).toBe(false);

    await robot!.find(".tree-caret").trigger("click");

    expect(panel(w).some((r) => r.kind === "row" && r.text === "MCU")).toBe(true);
    expect(caretName(folderNamed(w, "Robot")!)).toBe("caretDown");
  });

  it("indents nested assembly rows and caps the step", async () => {
    const fake = makeEngine(
      {
        parameters: {},
        features: [
          IMPORT([
            { name: "Robot", parent: null },
            { name: "Electronics", parent: 0 },
            { name: "MCU", parent: 1 },
            { name: "Header", parent: 1 },
          ]),
        ],
      },
      [
        { id: "b1", name: "MCU", nodeRef: "imp1/2" },
        { id: "b2", name: "Header", nodeRef: "imp1/3" },
      ],
    );
    const w = render(fake);
    for (const want of ["Robot", "Electronics"]) {
      await folderNamed(w, want)!.find(".tree-caret").trigger("click");
    }

    // Bodies head 0, Robot 1, Electronics 2: 4 + 2 * 20, its caret under Robot's icon
    expect(folderNamed(w, "Robot")!.attributes("style")).toContain("padding-left: 24px");
    expect(folderNamed(w, "Electronics")!.attributes("style")).toContain("padding-left: 44px");
    const mcu = w.findAll(".feature-row").find((el) => el.find(".tree-label").text() === "MCU");
    // a depth 3 leaf takes the caret space it lacks: 4 + 3 * 20 + 20
    expect(mcu!.attributes("style")).toContain("padding-left: 84px");
  });

  it("clicking an assembly folder selects every body under it, subfolders included", async () => {
    const fake = makeEngine(
      {
        parameters: {},
        features: [
          IMPORT([
            { name: "Robot", parent: null },
            { name: "Electronics", parent: 0 },
            { name: "MCU", parent: 1 },
            { name: "Header", parent: 1 },
            { name: "Frame", parent: 0 },
          ]),
        ],
      },
      [
        { id: "b1", name: "MCU", nodeRef: "imp1/2" },
        { id: "b2", name: "Header", nodeRef: "imp1/3" },
        { id: "b3", name: "Frame", nodeRef: "imp1/4" },
      ],
    );
    const w = render(fake);
    const robot = folderNamed(w, "Robot")!;
    await robot.trigger("click");
    expect(caretName(folderNamed(w, "Robot")!)).toBe("caretRight");
    expect(new Set(fake.engine.viewport.getSelectedBodies())).toEqual(new Set(["b1", "b2", "b3"]));

    await folderNamed(w, "Robot")!.trigger("dblclick");
    expect(caretName(folderNamed(w, "Robot")!)).toBe("caretDown");
  });

  it("renders a product name containing markup as literal text, escaped exactly once", () => {
    const evil = "<img src=x onerror=alert(1)> Bracket & Plate";
    const fake = makeEngine(
      {
        parameters: {},
        features: [
          IMPORT([
            { name: evil, parent: null },
            { name: "a", parent: 0 },
            { name: "b", parent: 0 },
          ]),
        ],
      },
      [
        { id: "b1", name: "a", nodeRef: "imp1/1" },
        { id: "b2", name: "b", nodeRef: "imp1/2" },
      ],
    );
    const w = render(fake);

    expect(w.findAll("img")).toHaveLength(0);
    // Not "&amp;", {{ }} escapes for us, so an esc() left in place here would
    // show the ampersand entity to the user.
    expect(panel(w).map((r) => r.text)).toContain(evil);
  });

  it("narrows the tree to one kind of item, and back", async () => {
    const fake = makeEngine(
      { parameters: {}, features: [sketch("s1"), { id: "dp", type: "datumPlane", plane: "XY", offset: 5 } as Feature] },
      [{ id: "b1", name: "Body1" }],
    );
    const w = render(fake);
    await nextTick();
    const heads = () =>
      panel(w)
        .filter((r) => r.kind === "folder")
        .map((r) => r.text);
    expect(heads()).toEqual(["Origin", "Planes", "Bodies", "Sketches"]);

    const select = w.getComponent(Select);
    await select.setValue("sketches");
    expect(heads()).toEqual(["Sketches"]);
    // The Bodies folder's own empty state must go with it, under "Sketches" a
    // "No bodies yet" row would be answering a question nobody asked.
    expect(panel(w).some((r) => r.text.includes("bodies"))).toBe(false);

    await select.setValue("planes");
    expect(heads()).toEqual(["Origin", "Planes"]);

    await select.setValue("all");
    expect(heads()).toEqual(["Origin", "Planes", "Bodies", "Sketches"]);
  });

  it("draws a contributed section between the document's structure and its bodies", async () => {
    const fake = makeEngine({ parameters: {}, features: [sketch("s1")] }, [{ id: "b1", name: "Body1" }]);
    contribute("Some.Body", {
      browserSections: [{ key: "marker", component: MarkerSection }],
    });
    const w = render(fake);
    await nextTick();
    const heads = panel(w)
      .filter((r) => r.kind === "folder")
      .map((r) => r.text);
    expect(heads).toEqual(["Origin", "Contributed", "Bodies", "Sketches"]);
  });

  it("forgets a section when its plugin stops", async () => {
    // The control for the case above: a section that appears and never leaves
    // would pass that test and would be a panel that keeps drawing a switched-off
    // capability's panel until the window is reloaded.
    const fake = makeEngine({ parameters: {}, features: [] }, [{ id: "b1", name: "Body1" }]);
    const off = contribute("Some.Body", {
      browserSections: [{ key: "marker", component: MarkerSection }],
    });
    const w = render(fake);
    await nextTick();
    expect(w.find(".marker").exists()).toBe(true);
    off();
    await nextTick();
    expect(w.find(".marker").exists()).toBe(false);
  });

  it("hides a contributed section with the filter section it named", async () => {
    const fake = makeEngine({ parameters: {}, features: [sketch("s1")] }, [{ id: "b1", name: "Body1" }]);
    contribute("Some.Body", {
      browserSections: [{ key: "marker", component: MarkerSection, filter: "palette" }],
    });
    const w = render(fake);
    await nextTick();
    expect(w.find(".marker").exists()).toBe(true);

    await w.getComponent(Select).setValue("sketches");
    expect(w.find(".marker").exists()).toBe(false);

    // ...and back, with the bodies it rides alongside.
    await w.getComponent(Select).setValue("bodies");
    expect(w.find(".marker").exists()).toBe(true);
  });

  it("shows a contributed section that names no filter under every filter", async () => {
    // A section may name one of the panel's own filter sections to be hidden
    // with, and a plugin's section usually corresponds to none of them. The
    // panel cannot guess, and the wrong guess is a section that vanishes under a
    // filter nobody told it about.
    const fake = makeEngine({ parameters: {}, features: [sketch("s1")] }, [{ id: "b1", name: "Body1" }]);
    contribute("Some.Body", {
      browserSections: [{ key: "marker", component: MarkerSection }],
    });
    const w = render(fake);
    await nextTick();
    await w.getComponent(Select).setValue("sketches");
    expect(w.find(".marker").exists()).toBe(true);
  });

  it("gives a body no colour swatch while nothing says it has a colour", async () => {
    // The assignment stays in the document, this is about what is offered, not
    // about what is stored. A chip nobody can explain or change is worse than no
    // chip: the menu that would change it comes from the same capability.
    const fake = makeEngine({ parameters: {}, features: [] }, [{ id: "b1", name: "Body1" }]);
    fake.store.setBodyColorSlot("b1", 0);
    const w = render(fake);
    await nextTick();
    expect(w.find(".tree-swatch").exists()).toBe(false);

    contribute("Some.Body", { palette: () => [{ name: "Slot 1", color: "#ff0000" }] });
    await nextTick();
    expect(w.find(".tree-swatch").exists()).toBe(true);
  });

  it("hides every body under an assembly node from its eye", async () => {
    const fake = makeEngine(
      {
        parameters: {},
        features: [
          IMPORT([
            { name: "Robot", parent: null },
            { name: "a", parent: 0 },
            { name: "b", parent: 0 },
          ]),
        ],
      },
      [
        { id: "b1", name: "a", nodeRef: "imp1/1" },
        { id: "b2", name: "b", nodeRef: "imp1/2" },
      ],
    );
    const w = render(fake);
    expect(eyeName(folderNamed(w, "Robot"))).toBe("visible");

    await clickEye(folderNamed(w, "Robot")!);

    expect(fake.engine.store.isBodyVisible("b1")).toBe(false);
    expect(fake.engine.store.isBodyVisible("b2")).toBe(false);
    // ...and the click must NOT also have collapsed the section it hid
    const robot = folderNamed(w, "Robot");
    expect(caretName(robot)).toBe("caretRight");
    expect(eyeName(robot)).toBe("hidden");
  });
  // --- showing and hiding many rows at once ----------------------------------

  it("paints a press on one sketch eye across every sketch the drag crosses, skipped rows too", async () => {
    const fake = makeEngine({
      parameters: {},
      features: ["a", "b", "c", "d", "e"].map((n) => sketch(n, n.toUpperCase())),
    });
    const w = render(fake);
    await pressEye(rowNamed(w, "A"));
    // one frame of a fast drag: straight from A into D, never entering B or C
    await rowNamed(w, "D").trigger("pointerenter");
    expect(["a", "b", "c", "d", "e"].map(fake.isSketchVisible)).toEqual([false, false, false, false, true]);
    // the button comes up anywhere, and the drag is over
    window.dispatchEvent(new Event("pointerup"));
    await rowNamed(w, "E").trigger("pointerenter");
    expect(fake.isSketchVisible("e")).toBe(true);
  });

  it("gives every crossed row the pressed row's NEW state instead of flipping each one", async () => {
    const fake = makeEngine({ parameters: {}, features: [sketch("a", "A"), sketch("b", "B"), sketch("c", "C")] });
    fake.store.setSketchVisibility("b", false);
    const w = render(fake);
    await pressEye(rowNamed(w, "A"));
    await rowNamed(w, "C").trigger("pointerenter");
    window.dispatchEvent(new Event("pointerup"));
    expect(["a", "b", "c"].map(fake.isSketchVisible)).toEqual([false, false, false]);
  });

  it("leaves the bodies alone when a sketch drag runs on into them", async () => {
    const fake = makeEngine({ parameters: {}, features: [sketch("a", "A"), sketch("b", "B")] }, [
      { id: "body1", name: "Bracket" },
    ]);
    const w = render(fake);
    await pressEye(rowNamed(w, "A"));
    await rowNamed(w, "Bracket").trigger("pointerenter");
    window.dispatchEvent(new Event("pointerup"));
    expect(fake.store.isBodyVisible("body1")).toBe(true);
    expect(fake.bodyWrites).toHaveLength(0);
  });

  it("paints across bodies in one batched write per step, however many rows a step crossed", async () => {
    const names = ["A", "B", "C", "D", "E"];
    const fake = makeEngine(
      { parameters: {}, features: [] },
      names.map((n, i) => ({ id: `b${i + 1}`, name: n })),
    );
    const w = render(fake);
    await pressEye(rowNamed(w, "A"));
    await rowNamed(w, "E").trigger("pointerenter");
    window.dispatchEvent(new Event("pointerup"));
    // every body hidden, and the whole model re-rendered twice, not five times
    expect(names.map((_, i) => fake.store.isBodyVisible(`b${i + 1}`))).toEqual([false, false, false, false, false]);
    expect(fake.bodyWrites).toHaveLength(2);
  });

  it("shows only the Alt-pressed sketch, and puts the rest back on a second Alt-press", async () => {
    const fake = makeEngine({ parameters: {}, features: [sketch("a", "A"), sketch("b", "B"), sketch("c", "C")] });
    fake.store.setSketchVisibility("c", false);
    const w = render(fake);
    await clickEye(rowNamed(w, "B"), { altKey: true });
    expect(["a", "b", "c"].map(fake.isSketchVisible)).toEqual([false, true, false]);
    await clickEye(rowNamed(w, "B"), { altKey: true });
    expect(["a", "b", "c"].map(fake.isSketchVisible)).toEqual([true, true, false]);
  });

  it("does not pick a body up when a press on its eye turns into a drag", async () => {
    const fake = makeEngine({ parameters: {}, features: [] }, [{ id: "body1", name: "Bracket" }]);
    const w = render(fake);
    const browser = useBrowserStore();
    await pressEye(rowNamed(w, "Bracket"));
    await rowNamed(w, "Bracket").trigger("dragstart");
    expect(browser.drag).toBeNull();
    window.dispatchEvent(new Event("pointerup"));
    // an ordinary drag of the row still files the body
    await rowNamed(w, "Bracket").trigger("dragstart");
    expect(browser.drag).not.toBeNull();
  });

  // --- selecting several rows --------------------------------------------------

  it("takes a Shift-click run of sketches and offers to hide the whole run", async () => {
    const fake = makeEngine({ parameters: {}, features: ["a", "b", "c", "d"].map((n) => sketch(n, n.toUpperCase())) });
    const w = render(fake);
    await rowNamed(w, "A").trigger("click");
    await rowNamed(w, "C").trigger("click", { shiftKey: true });
    await nextTick();
    expect(["A", "B", "C", "D"].map((n) => rowNamed(w, n).classes("selected"))).toEqual([true, true, true, false]);

    await rowNamed(w, "B").trigger("contextmenu");
    const items = vi.mocked(contextMenu).mock.calls.at(-1)![2] as CtxItem[];
    const visibility = items.find((i) => i.label === "Visibility");
    visibility!.children!.find((c) => c.label === "Hide these 3")!.onClick!();
    expect(["a", "b", "c", "d"].map(fake.isSketchVisible)).toEqual([false, false, false, true]);
  });

  it("Ctrl adds a sketch to the selection and takes it back out", async () => {
    const fake = makeEngine({ parameters: {}, features: [sketch("a", "A"), sketch("b", "B")] });
    const w = render(fake);
    await rowNamed(w, "A").trigger("click");
    await rowNamed(w, "B").trigger("click", { ctrlKey: true });
    await nextTick();
    expect(["A", "B"].map((n) => rowNamed(w, n).classes("selected"))).toEqual([true, true]);
    await rowNamed(w, "A").trigger("click", { ctrlKey: true });
    await nextTick();
    expect(["A", "B"].map((n) => rowNamed(w, n).classes("selected"))).toEqual([false, true]);
  });

  describe("planes and datums", () => {
    const plane = (id: string, name: string) => ({ id, type: "datumPlane", plane: "XY", offset: 1, name }) as Feature;
    const axis = (id: string, name: string) =>
      ({ id, type: "datumAxis", origin: [0, 0, 0], dir: [0, 0, 1], name }) as Feature;
    const lit = (w: VueWrapper, names: string[]) => names.map((n) => rowNamed(w, n).classes("selected"));
    const menuOf = async (w: VueWrapper, name: string) => {
      await rowNamed(w, name).trigger("contextmenu");
      return vi.mocked(contextMenu).mock.calls.at(-1)![2] as CtxItem[];
    };
    const four = () =>
      makeEngine({
        parameters: {},
        features: [plane("p1", "A"), plane("p2", "B"), plane("p3", "C"), plane("p4", "D")],
      });

    it("a plain click selects one plane, Ctrl toggles, Shift takes a run, as the body list does", async () => {
      const w = render(four());
      await rowNamed(w, "A").trigger("click");
      await rowNamed(w, "C").trigger("click", { ctrlKey: true });
      expect(lit(w, ["A", "B", "C", "D"])).toEqual([true, false, true, false]);
      await rowNamed(w, "A").trigger("click", { metaKey: true });
      expect(lit(w, ["A", "B", "C", "D"])).toEqual([false, false, true, false]);
      await rowNamed(w, "B").trigger("click");
      await rowNamed(w, "D").trigger("click", { shiftKey: true });
      expect(lit(w, ["A", "B", "C", "D"])).toEqual([false, true, true, true]);
      await rowNamed(w, "A").trigger("click");
      expect(lit(w, ["A", "B", "C", "D"])).toEqual([true, false, false, false]);
    });

    it("lights every picked plane in the view, as one plane lights alone", async () => {
      const fake = four();
      const w = render(fake);
      await rowNamed(w, "A").trigger("click");
      await rowNamed(w, "B").trigger("click", { shiftKey: true });
      expect(fake.lit).toEqual(["p1", ["p1", "p2"]]);
    });

    it("hides several picked planes in one write and deletes them as one step", async () => {
      const fake = four();
      const w = render(fake);
      await rowNamed(w, "A").trigger("click");
      await rowNamed(w, "C").trigger("click", { shiftKey: true });
      const items = await menuOf(w, "B");
      items.find((i) => i.label === "Visibility")!.children!.find((c) => c.label === "Hide these 3")!.onClick!();
      expect(fake.planeWrites).toEqual([
        new Map([
          ["p1", false],
          ["p2", false],
          ["p3", false],
        ]),
      ]);
    });

    it("offers Delete on the whole selection, and single-plane actions off with the reason", async () => {
      const fake = four();
      const w = render(fake);
      await rowNamed(w, "A").trigger("click");
      await rowNamed(w, "B").trigger("click", { ctrlKey: true });
      const items = await menuOf(w, "A");
      const cut = items.find((i) => i.label.startsWith("Cut all bodies"))!;
      expect(cut).toMatchObject({ label: "Cut all bodies (select one plane)", disabled: true });
      expect(items.find((i) => i.label.startsWith("Rename"))).toMatchObject({ disabled: true });
      items.find((i) => i.label === "Delete")!.onClick!();
      expect(fake.removed).toEqual([["p1", "p2"]]);
      expect(useToastStore().items.map((t) => [t.message, t.action?.label])).toEqual([["Deleted 2 steps", "Undo"]]);
    });

    it("a plain right-click on a plane outside the selection acts on that plane alone", async () => {
      const fake = four();
      const w = render(fake);
      await rowNamed(w, "A").trigger("click");
      await rowNamed(w, "B").trigger("click", { ctrlKey: true });
      const items = await menuOf(w, "D");
      expect(items.find((i) => i.label.startsWith("Cut all bodies"))!.disabled).toBeUndefined();
      items.find((i) => i.label === "Delete")!.onClick!();
      expect(fake.removed).toEqual([["p4"]]);
    });

    it("selects datum axes the same way", async () => {
      const w = render(makeEngine({ parameters: {}, features: [axis("a1", "X1"), axis("a2", "X2")] }));
      await rowNamed(w, "X1").trigger("click");
      await rowNamed(w, "X2").trigger("click", { shiftKey: true });
      expect(lit(w, ["X1", "X2"])).toEqual([true, true]);
    });

    it("selects origin planes with Ctrl or Shift, and a plain click still starts the sketch", async () => {
      const fake = makeEngine({ parameters: {}, features: [] });
      const w = render(fake);
      await rowNamed(w, "XY plane").trigger("click", { ctrlKey: true });
      await rowNamed(w, "YZ plane").trigger("click", { shiftKey: true });
      expect(lit(w, ["XY plane", "XZ plane", "YZ plane"])).toEqual([true, true, true]);
      const enter = (fake.engine as unknown as { sketch: { enter: ReturnType<typeof vi.fn> } }).sketch.enter;
      expect(enter).not.toHaveBeenCalled();
      await rowNamed(w, "XZ plane").trigger("click");
      expect(enter).toHaveBeenCalledWith("XZ", fake.store);
    });

    it("keeps planes and sketches as separate runs", async () => {
      const w = render(
        makeEngine({ parameters: {}, features: [sketch("s1", "S1"), plane("p1", "A"), plane("p2", "B")] }),
      );
      await rowNamed(w, "S1").trigger("click");
      await rowNamed(w, "B").trigger("click", { shiftKey: true });
      expect(lit(w, ["S1", "A", "B"])).toEqual([false, false, true]);
    });
  });

  it("takes a Shift-click run of bodies into the viewport's selection", async () => {
    const fake = makeEngine(
      { parameters: {}, features: [] },
      ["A", "B", "C", "D"].map((n, i) => ({ id: `b${i + 1}`, name: n })),
    );
    const w = render(fake);
    await rowNamed(w, "A").trigger("click");
    await rowNamed(w, "C").trigger("click", { shiftKey: true });
    const viewport = (fake.engine as unknown as { viewport: { getSelectedBodies(): string[] } }).viewport;
    expect(viewport.getSelectedBodies()).toEqual(["b1", "b2", "b3"]);
  });

  it("keeps unchanged row callbacks stable when body selection changes", async () => {
    const fake = makeEngine(
      { parameters: {}, features: [] },
      ["A", "B", "C"].map((name, i) => ({ id: `b${i + 1}`, name })),
    );
    const w = render(fake);
    const body = (label: string) => w.findAllComponents(TreeRow).find((row) => row.props("label") === label)!;
    const callbackProps = [
      "activate",
      "eyeDown",
      "toggleVis",
      "eyeOver",
      "rename",
      "remove",
      "extraMenu",
      "dragStart",
      "acceptDrop",
      "dropHere",
    ] as const;
    const before = Object.fromEntries(callbackProps.map((name) => [name, body("B").props(name)]));

    useBrowserStore().setSelectedBodies(["b1"]);
    await nextTick();

    expect(body("A").props("selected")).toBe(true);
    expect(body("B").props("selected")).toBe(false);
    for (const name of callbackProps) expect(body("B").props(name), name).toBe(before[name]);
  });

  it("updates selection without rebuilding structural feature or body rows", async () => {
    const fake = makeEngine(
      { parameters: {}, features: [sketch("s1", "Profile")] },
      ["A", "B"].map((name, i) => ({ id: `b${i + 1}`, name })),
    );
    const bodyTree = vi.spyOn(fake.store, "bodyElementMap");
    const featureState = vi.spyOn(fake.store, "isSuppressed");
    const w = render(fake);
    await nextTick();
    const bodyTreeCalls = bodyTree.mock.calls.length;
    const featureStateCalls = featureState.mock.calls.length;
    expect(bodyTreeCalls).toBeGreaterThan(0);
    expect(featureStateCalls).toBeGreaterThan(0);

    useBrowserStore().setSelectedBodies(["b1"]);
    await nextTick();
    expect(rowNamed(w, "A").classes()).toContain("selected");
    expect(bodyTree).toHaveBeenCalledTimes(bodyTreeCalls);
    expect(featureState).toHaveBeenCalledTimes(featureStateCalls);

    fake.engine.selectFeature("s1");
    await nextTick();
    expect(rowNamed(w, "Profile").classes()).toContain("selected");
    expect(bodyTree).toHaveBeenCalledTimes(bodyTreeCalls);
    expect(featureState).toHaveBeenCalledTimes(featureStateCalls);
  });
});

// MO-3: Offset Plane waiting for "a plane or face", the YZ row clicked. The row
// used to run its own "sketch on it" and abandon the tool.
describe("a row click while a tool waits for a pick", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
  });

  const docWithDatums = (): CadDocument => ({
    parameters: {},
    features: [
      sketch("s1"),
      { id: "dp", type: "datumPlane", plane: "XY", offset: 5 } as Feature,
      { id: "ax", type: "datumAxis", origin: [1, 2, 3], dir: [0, 0, 1], name: "Axis1" } as Feature,
    ],
  });
  const eng = (fake: ReturnType<typeof makeEngine>) =>
    fake.engine as unknown as {
      sketch: { enter: ReturnType<typeof vi.fn> };
      setStatus: ReturnType<typeof vi.fn>;
      toolOwnsScreen: () => boolean;
    };

  it("with no tool waiting, an Origin plane row still starts a sketch on it", async () => {
    const fake = makeEngine(docWithDatums());
    const w = render(fake);
    await nextTick();
    await rowNamed(w, "YZ plane").trigger("click");
    expect(eng(fake).sketch.enter).toHaveBeenCalledWith("YZ", fake.store);
  });

  it("a waiting plane pick takes the Origin row instead of the sketch shortcut", async () => {
    const fake = makeEngine(docWithDatums());
    const w = render(fake);
    await nextTick();
    const got: TreePick[] = [];
    awaitTreePick(
      (p) => {
        got.push(p);
        return true;
      },
      () => {},
    );
    await rowNamed(w, "YZ plane").trigger("click");
    expect(got).toEqual([{ kind: "basePlane", plane: "YZ" }]);
    expect(eng(fake).sketch.enter).not.toHaveBeenCalled();
  });

  it("a datum row reaches the tool resolved, where the viewport draws it", async () => {
    const fake = makeEngine(docWithDatums());
    const w = render(fake);
    await nextTick();
    const got: TreePick[] = [];
    awaitTreePick(
      (p) => {
        got.push(p);
        return true;
      },
      () => {},
    );
    await rowNamed(w, "Plane1").trigger("click");
    await rowNamed(w, "Axis1").trigger("click");
    expect(got).toEqual([
      { kind: "datumPlane", id: "dp", def: DATUM_DEF },
      { kind: "datumAxis", id: "ax", origin: [1, 2, 3], dir: [0, 0, 1] },
    ]);
  });

  it("a row the tool refuses gives its hint, runs nothing and keeps the tool waiting", async () => {
    const fake = makeEngine(docWithDatums(), [{ id: "b1", name: "Body1" }]);
    const w = render(fake);
    await nextTick();
    awaitTreePick(
      () => "That row is a base plane, this step needs one body",
      () => {},
    );
    await rowNamed(w, "YZ plane").trigger("click");
    await rowNamed(w, "Body1").trigger("click");
    expect(eng(fake).sketch.enter).not.toHaveBeenCalled();
    expect(fake.engine.viewport.getSelectedBodies()).toEqual([]);
    expect(eng(fake).setStatus).toHaveBeenCalledWith("That row is a base plane, this step needs one body", "", {
      silent: true,
    });
    expect(treePickWaiting()).toBe(true);
  });

  it("a tool that takes no rows refuses them with a hint rather than being abandoned", async () => {
    const fake = makeEngine(docWithDatums());
    eng(fake).toolOwnsScreen = () => true;
    const w = render(fake);
    await nextTick();
    await rowNamed(w, "YZ plane").trigger("click");
    expect(eng(fake).sketch.enter).not.toHaveBeenCalled();
    expect(eng(fake).setStatus).toHaveBeenCalledTimes(1);
  });

  it("a double-click cannot open a sketch for editing under a waiting tool", async () => {
    const fake = makeEngine(docWithDatums());
    const edit = vi.fn();
    (fake.engine as unknown as { editFeature: () => void }).editFeature = edit;
    const w = render(fake);
    await nextTick();
    awaitTreePick(
      () => "no",
      () => {},
    );
    await rowNamed(w, "Sketch1").trigger("dblclick");
    expect(edit).not.toHaveBeenCalled();
    expect(eng(fake).setStatus).toHaveBeenLastCalledWith("Finish the active tool first, or press Esc", "", {
      silent: true,
    });
  });
});

describe("a row double click while another edit is open", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
  });

  function withOpenEdit(fake: ReturnType<typeof makeEngine>) {
    const log: string[] = [];
    const tools: Record<string, unknown> = {};
    for (const n of [
      "edgeFeature",
      "targetEdit",
      "pressPull",
      "faceOffset",
      "draft",
      "thread",
      "textOnFace",
      "hole",
      "loft",
      "pattern",
      "mirror",
      "planeOffset",
      "datumPose",
      "lightAim",
      "extrude",
      "joint",
      "mechanism",
      "move",
    ])
      tools[n] = { active: false, cancel: () => {} };
    const revolve = {
      active: true,
      cancel: () => {
        revolve.active = false;
        log.push("cancel:revolvePitch");
      },
    };
    tools.revolvePitch = revolve;
    tools.measure = { active: false, stop: () => {} };
    tools.section = { active: false, picking: false, stop: () => {} };
    Object.assign(fake.store, { isSuppressed: () => false, rollbackIndex: 9, editPreviewId: null });
    Object.assign(fake.engine, {
      tools,
      selectedFeature: "rv",
      toolOwnsScreen: () => revolve.active,
      toolAtWork: () => revolve.active,
      editFeature: (id: string) => {
        log.push(`edit:${id}`);
      },
    });
    return log;
  }

  it("closes an untouched revolve edit and edits the row's feature", async () => {
    const fake = makeEngine({
      parameters: {},
      features: [sketch("s1"), { id: "rv", type: "revolve", sketch: "s1" } as Feature],
    });
    const log = withOpenEdit(fake);
    const w = render(fake);
    await nextTick();
    await rowNamed(w, "Sketch1").trigger("dblclick");
    expect(log).toEqual(["cancel:revolvePitch", "edit:s1"]);
  });

  const revolveDoc = (): CadDocument => ({
    parameters: {},
    features: [sketch("s1"), { id: "rv", type: "revolve", sketch: "s1" } as Feature],
  });

  it("closes a tool waiting for a row through commands and edits the row's feature, as with no pick", async () => {
    const fake = makeEngine(revolveDoc());
    const log = withOpenEdit(fake);
    const tool = (fake.engine as unknown as { tools: { revolvePitch: { cancel: () => void } } }).tools.revolvePitch;
    const cancel = tool.cancel;
    const release = awaitTreePick(
      () => "no",
      () => tool.cancel(),
      { keepsOnRewind: true, keepsOnCommand: true },
    );
    tool.cancel = () => {
      cancel();
      release();
    };
    const w = render(fake);
    await nextTick();
    await rowNamed(w, "Sketch1").trigger("dblclick");
    expect(log).toEqual(["cancel:revolvePitch", "edit:s1"]);
    expect(treePickWaiting()).toBe(false);
  });

  it("ends a pick with no tool behind it, as Stress's Click faces, and edits the row's feature", async () => {
    const fake = makeEngine(revolveDoc());
    const log = withOpenEdit(fake);
    (fake.engine as unknown as { tools: { revolvePitch: { active: boolean } } }).tools.revolvePitch.active = false;
    awaitTreePick(
      () => "no",
      () => log.push("stop:placing"),
      { keepsOnRewind: true, keepsOnCommand: true },
    );
    const w = render(fake);
    await nextTick();
    await rowNamed(w, "Sketch1").trigger("dblclick");
    expect(log).toEqual(["stop:placing", "edit:s1"]);
  });
});

describe("Items head and foot controls", () => {
  it("the kind filter is a base Select that picks from its own list", async () => {
    const fake = makeEngine({ parameters: {}, features: [sketch("s1")] }, [{ id: "b1", name: "Body1" }]);
    const w = mount(BrowserPane, { global: { provide: { [ENGINE as symbol]: fake.engine } }, attachTo: document.body });
    const trigger = w.get("#browser-filter");
    expect([trigger.attributes("role"), trigger.attributes("title")]).toEqual([
      "combobox",
      "Show only one kind of item",
    ]);
    await trigger.trigger("click");
    await nextTick();
    const opt = [...document.querySelectorAll<HTMLElement>('[role="option"]')].find(
      (o) => o.textContent?.trim() === "Sketches",
    );
    opt!.click();
    await nextTick();
    const heads = w.findAll(".tree-folder .tree-label").map((l) => l.text());
    expect(heads).toEqual(["Sketches"]);
    w.unmount();
  });

  it("More and the close are base icon buttons, More opens its menu by the button", async () => {
    const w = render(makeEngine({ parameters: {}, features: [] }, []));
    const more = w.get(".float-card-more");
    expect([more.classes("icon-btn"), more.attributes("aria-label")]).toEqual([true, "More"]);
    vi.mocked(contextMenu).mockClear();
    await more.trigger("click");
    expect(vi.mocked(contextMenu)).toHaveBeenCalledTimes(1);
    const close = w.get("#browser .float-card-close");
    expect(close.attributes("title")).toContain("Hide the items");
    await close.trigger("click");
    expect(useShellStore().itemsOpen).toBe(false);
  });
});

describe("Items tree by keys", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
  });
  // Vue skips a handler attached in the same ms an event was first seen, see TreeControls.spec.ts.
  async function open(fake: ReturnType<typeof makeEngine>) {
    const w = mount(BrowserPane, { global: { provide: { [ENGINE as symbol]: fake.engine } }, attachTo: document.body });
    await nextTick();
    await new Promise((r) => setTimeout(r, 2));
    return w;
  }
  function press(key: string, init: KeyboardEventInit = {}) {
    const e = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init });
    (document.activeElement ?? document.body).dispatchEvent(e);
    return e;
  }
  const focusOn = (el: { element: Element }) => (el.element as HTMLElement).focus();
  const focusedLabel = () => document.activeElement?.getAttribute("aria-label");

  it("is a multiselectable tree named Items whose heads and rows carry level, position and state", async () => {
    contribute("p", { browserSections: [{ key: "referenceImages", component: MarkerSection }] });
    const fake = makeEngine({ parameters: {}, features: [sketch("s1"), sketch("s2")] }, []);
    const w = await open(fake);
    const tree = w.get('#browser .float-card-body [role="tree"]');
    expect([tree.attributes("aria-label"), tree.attributes("aria-multiselectable")]).toEqual(["Items", "true"]);
    const head = folderNamed(w, "Sketches")!;
    expect([head.attributes("role"), head.attributes("aria-level"), head.attributes("aria-expanded")]).toEqual([
      "treeitem",
      "1",
      "true",
    ]);
    const s2 = rowNamed(w, "Sketch2");
    expect(["aria-level", "aria-posinset", "aria-setsize", "aria-selected"].map((a) => s2.attributes(a))).toEqual([
      "2",
      "2",
      "2",
      "false",
    ]);
    // A tree may own only rows and groups of rows, so a section's own controls sit inside a row named by it.
    expect(tree.find('[role="group"]').exists()).toBe(false);
    const section = tree.get('[role="treeitem"][aria-label="Reference images"]');
    expect(["aria-level", "aria-selected"].map((a) => section.attributes(a))).toEqual(["1", undefined]);
    expect(section.find('[role="treeitem"]').exists()).toBe(false);
    const empty = w.get(".empty-state");
    expect([empty.attributes("role"), empty.attributes("aria-disabled"), empty.attributes("aria-selected")]).toEqual([
      "treeitem",
      "true",
      undefined,
    ]);
    w.unmount();
  });

  it("walks the rows by arrows, and Space adds a body to the selection as a Ctrl click does", async () => {
    const fake = makeEngine({ parameters: {}, features: [] }, [
      { id: "b1", name: "Body1" },
      { id: "b2", name: "Body2" },
    ]);
    const w = await open(fake);
    await rowNamed(w, "Body1").trigger("click");
    focusOn(rowNamed(w, "Body1"));
    expect(press("ArrowDown").defaultPrevented).toBe(true);
    expect(focusedLabel()).toBe("Body2");
    press(" ");
    expect(fake.engine.viewport.getSelectedBodies()).toEqual(["b1", "b2"]);
    press(" ");
    expect(fake.engine.viewport.getSelectedBodies()).toEqual(["b1"]);
    w.unmount();
  });

  it("closes a section on Enter and opens it again on Right, and its head says so", async () => {
    const fake = makeEngine({ parameters: {}, features: [sketch("s1")] }, []);
    const w = await open(fake);
    focusOn(folderNamed(w, "Sketches")!);
    press("Enter");
    await nextTick();
    expect([
      useBrowserStore().isCollapsed("f:Sketches"),
      folderNamed(w, "Sketches")!.attributes("aria-expanded"),
    ]).toEqual([true, "false"]);
    press("ArrowRight");
    await nextTick();
    expect(folderNamed(w, "Sketches")!.attributes("aria-expanded")).toBe("true");
    press("ArrowDown");
    expect(focusedLabel()).toBe("Sketch1");
    w.unmount();
  });

  it("deletes the focused row on Delete without the window's Delete also running", async () => {
    const fake = makeEngine({ parameters: {}, features: [sketch("s1"), sketch("s2")] }, []);
    const w = await open(fake);
    const heard: string[] = [];
    const spy = (e: KeyboardEvent) => heard.push(e.key);
    window.addEventListener("keydown", spy);
    focusOn(rowNamed(w, "Sketch2"));
    press("Delete");
    window.removeEventListener("keydown", spy);
    expect([fake.removed, heard]).toEqual([[["s2"]], []]);
    w.unmount();
  });

  it("deletes the whole selection the focused body is in as one step, never part of it", async () => {
    const fake = makeEngine({ parameters: {}, features: [] }, [
      { id: "b1", name: "Body1" },
      { id: "b2", name: "Body2" },
      { id: "b3", name: "Body3" },
    ]);
    const w = await open(fake);
    await rowNamed(w, "Body1").trigger("click");
    await rowNamed(w, "Body2").trigger("click", { shiftKey: true });
    // The real viewport hands its selection back to the browser store, the fake one does not.
    useBrowserStore().setSelectedBodies(fake.engine.viewport.getSelectedBodies());
    await nextTick();
    focusOn(rowNamed(w, "Body2"));
    press("Backspace");
    expect(fake.removedBodies).toEqual([["b1", "b2"]]);
    w.unmount();
  });

  it("leaves Delete to the window after a click that unpicked its row, which removes the picked rows as before", async () => {
    const fake = makeEngine({ parameters: {}, features: [sketch("s1"), sketch("s2")] }, []);
    const w = await open(fake);
    const heard: string[] = [];
    const spy = (e: KeyboardEvent) => heard.push(e.key);
    window.addEventListener("keydown", spy);
    await rowNamed(w, "Sketch1").trigger("click");
    await rowNamed(w, "Sketch2").trigger("click", { ctrlKey: true });
    await rowNamed(w, "Sketch2").trigger("pointerdown");
    await rowNamed(w, "Sketch2").trigger("click", { ctrlKey: true });
    focusOn(rowNamed(w, "Sketch2"));
    press("Delete");
    window.removeEventListener("keydown", spy);
    expect([rowNamed(w, "Sketch2").attributes("aria-selected"), fake.removed, heard]).toEqual([
      "false",
      [],
      ["Delete"],
    ]);
    w.unmount();
  });

  it("gives a plugin section that draws nothing no row and no Tab stop, and a row once it draws", async () => {
    const shown = ref(false);
    const Maybe = { setup: () => ({ shown }), template: `<div v-if="shown" class="marker">Contributed</div>` };
    contribute("p", { browserSections: [{ key: "referenceImages", component: Maybe }] });
    const fake = makeEngine({ parameters: {}, features: [] }, [{ id: "b1", name: "Body1" }]);
    const w = await open(fake);
    const settle = () => new Promise((r) => setTimeout(r, 0)).then(() => nextTick());
    const state = () => {
      const tops = w.findAll('[role="treeitem"][aria-level="1"]');
      return [
        w.findAll('[aria-label="Reference images"]').length,
        w.findAll("[data-tree-item]").filter((r) => r.attributes("tabindex") === "0").length,
        folderNamed(w, "Bodies")!.attributes("aria-setsize") === String(tops.length),
      ];
    };
    await settle();
    expect(state()).toEqual([0, 1, true]);
    shown.value = true;
    await settle();
    await settle();
    expect([...state(), w.find(".marker").exists()]).toEqual([1, 1, true, true]);
    w.unmount();
  });

  it("offers Show only these on an element head, the eye's Alt click by keys", async () => {
    const fake = makeEngine({ parameters: {}, features: [] }, [
      { id: "b1", name: "Body1" },
      { id: "b2", name: "Body2" },
      { id: "b3", name: "Body3" },
    ]);
    const w = await open(fake);
    const rig = fake.store.addElement("Rig");
    fake.store.setBodiesElement(["b1", "b2"], rig);
    await nextTick();
    vi.mocked(contextMenu).mockClear();
    focusOn(folderNamed(w, "Rig")!);
    press("F10", { shiftKey: true });
    const items = vi.mocked(contextMenu).mock.calls.at(-1)![2] as CtxItem[];
    const visibility = items.find((i) => i.label === "Visibility")!;
    visibility.children!.find((c) => c.label === "Show only these 2")!.onClick!();
    expect(fake.bodyWrites.at(-1)).toEqual(
      new Map([
        ["b1", true],
        ["b2", true],
        ["b3", false],
      ]),
    );
    w.unmount();
  });

  it("rests the Tab stop on the selected row and says a suppressed row is suppressed", async () => {
    const fake = makeEngine({ parameters: {}, features: [sketch("s1"), sketch("s2")] }, []);
    fake.suppressed.add("s2");
    const w = await open(fake);
    await rowNamed(w, "Sketch2").trigger("click");
    await nextTick();
    const stops = w.findAll('[role="treeitem"]').filter((r) => r.attributes("tabindex") === "0");
    expect(stops.map((r) => r.attributes("aria-label"))).toEqual(["Sketch2"]);
    const s2 = rowNamed(w, "Sketch2");
    expect(w.get(`#${s2.attributes("aria-describedby")}`).text()).toBe("suppressed");
    w.unmount();
  });

  it("moves a sketch past its neighbour on Alt+Up and Alt+Down, keeps it focused and says where it went", async () => {
    const e1 = { id: "e1", type: "extrude", sketch: "s1" } as unknown as Feature;
    const fake = makeEngine({ parameters: {}, features: [sketch("s1", "Base"), e1, sketch("s2", "Lid")] }, []);
    const w = await open(fake);
    vi.mocked(announce).mockClear();
    focusOn(rowNamed(w, "Lid"));
    expect(press("ArrowUp", { altKey: true }).defaultPrevented).toBe(true);
    await nextTick();
    await nextTick();
    expect(fake.engine.store.document.features.map((f) => f.id)).toEqual(["s2", "s1", "e1"]);
    expect(focusedLabel()).toBe("Lid");
    press("ArrowDown", { altKey: true });
    await nextTick();
    expect(fake.engine.store.document.features.map((f) => f.id)).toEqual(["s1", "s2", "e1"]);
    expect(vi.mocked(announce).mock.calls.map((c) => c[0])).toEqual(["Moved Lid above Base", "Moved Lid below Base"]);
    w.unmount();
  });

  it("says a row at the end of its section or a body cannot move, and moves nothing", async () => {
    const fake = makeEngine({ parameters: {}, features: [sketch("s1"), sketch("s2")] }, [{ id: "b1", name: "Body1" }]);
    const w = await open(fake);
    vi.mocked(announce).mockClear();
    focusOn(rowNamed(w, "Sketch1"));
    press("ArrowUp", { altKey: true });
    focusOn(rowNamed(w, "Body1"));
    press("ArrowDown", { altKey: true });
    expect(fake.engine.store.document.features.map((f) => f.id)).toEqual(["s1", "s2"]);
    expect(vi.mocked(announce).mock.calls.map((c) => c[0])).toEqual([
      "Sketch1 is already first in Sketches",
      "Body1 keeps its place, only timeline features move",
    ]);
    w.unmount();
  });

  it("lets Alt+Up on an empty note pass without a word", async () => {
    const fake = makeEngine({ parameters: {}, features: [] }, []);
    const w = await open(fake);
    vi.mocked(announce).mockClear();
    focusOn(w.get(".empty-state"));
    press("ArrowUp", { altKey: true });
    expect(announce).not.toHaveBeenCalled();
    w.unmount();
  });
});

describe("BrowserPane in another language", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
  });
  afterEach(async () => {
    await setLanguage("system");
  });

  const folders = (w: VueWrapper) =>
    panel(w)
      .filter((r) => r.kind === "folder")
      .map((r) => r.text);
  const empties = (w: VueWrapper) => w.findAll(".empty-state").map((e) => e.text());

  it("reads its heading, folders, rows and empty states in German, keeps what is folded, and reads English again", async () => {
    const w = render(makeEngine({ parameters: {}, features: [] }));
    await setLanguage("de");
    await nextTick();
    expect(w.get("h2.float-card-title").text()).toBe("Elemente");
    expect(folders(w)).toEqual(["Ursprung", "Körper", "Skizzen"]);
    expect(
      panel(w)
        .filter((r) => r.kind === "row")
        .map((r) => r.text),
    ).toEqual(["XY-Ebene", "XZ-Ebene", "YZ-Ebene"]);
    expect(empties(w)).toEqual(["Noch keine Körper", "Noch keine Skizzen"]);
    expect(w.text()).toContain(de["items.tab.geometry"]);

    await folderNamed(w, "Skizzen")!.find(".tree-caret").trigger("click");
    expect(empties(w)).toEqual(["Noch keine Körper"]);

    await setLanguage("en");
    await nextTick();
    expect(w.get("h2.float-card-title").text()).toBe("Items");
    expect(folders(w)).toEqual(["Origin", "Bodies", "Sketches"]);
    expect(
      panel(w)
        .filter((r) => r.kind === "row")
        .map((r) => r.text),
    ).toEqual(["XY plane", "XZ plane", "YZ plane"]);
    expect(empties(w)).toEqual(["No bodies yet"]);
    w.unmount();
  });
});
