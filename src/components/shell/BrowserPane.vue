<script setup lang="ts">
import { chordsOf, fmtKeys } from "../../input/platform";
// A flat list of nodes, not nested components: the stylesheet targets that DOM (`.tree-child` is a padding, not a
// container) and the e2e suite walks it.

import { computed, onUnmounted, ref, shallowRef, useId, useTemplateRef, watch } from "vue";
import { useEngine } from "../../app/engineKey";
import { useWheelScroll } from "../../composables/useWheelScroll";
import { useDocValue } from "../../app/useDoc";
import { useSelectionStore } from "../../stores/selection";
import { useBrowserStore } from "../../stores/browser";
import TreeFolder from "./TreeFolder.vue";
import TreeRow from "./TreeRow.vue";
import Tree from "../ui/Tree.vue";
import TreeItem from "../ui/TreeItem.vue";
import PluginSectionItem from "./PluginSectionItem.vue";
import { itemsMove, itemsTreeMeta, sectionName } from "../../ui/itemsTree";
import { announce } from "../../ui/announce";
import IconButton from "../ui/IconButton.vue";
import Select from "../ui/Select.vue";
import Tabs from "../ui/Tabs.vue";
import { tabPanelAttrs } from "../ui/tabIds";
import GeometryList from "./GeometryList.vue";
import { useShellStore } from "../../stores/shell";
import { contextMenu } from "../../ui/menu";
import {
  bodyExtraMenu,
  buildBodyTree,
  collectGroupBodyIds,
  elementMoveMenu,
  elementPath,
  importColorMenu,
  importTrees,
  materialMenu,
  type BodyRef,
  type TreeGroup,
} from "../../ui/browserTree";
import { adoptImportedColors, exportModel, sketchFlatSource } from "../../io/files";
import { ancestryOf } from "../../document/elements";
import {
  BROWSER_FILTERS,
  getBrowserFilter,
  isBrowserSection,
  onBrowserFilterChange,
  sectionVisible,
  setBrowserFilter,
  type BrowserSection,
} from "../../ui/browserFilter";
import type { CtxItem } from "../../ui/menu";
import { actOn as actOnSelection, modsOf, selectGroup, selectRow } from "../../ui/rowSelection";
import { clickFeatureRow, deleteRows } from "../../app/featureRows";
import { VisibilityPaint } from "../../ui/visibilityPaint";
import { routeTreeClick, type TreePick } from "../../ui/treePick";
import { featurePick } from "../../app/featurePick";
import { BASE_PLANES, sketchOnPlane, treeClickDeps } from "../../app/planePick";
import { editHeldByPick, switchEdit } from "../../app/selection";
import { contributedBrowserSections, contributedPalette, onContribChange } from "../../plugins/contrib";
import type { Component } from "vue";
import { featuresOf } from "../../types";
import type { CadDocument, Feature } from "../../types";
import { bodyLabels } from "../../ui/bodyLabels";
import { datumPlaneName } from "../../ui/featureMeta";
import { t } from "../../i18n";

const engine = useEngine();

const pages = useId();
const PAGES = computed(() => [
  { value: "items", label: t("items.tab.items") },
  { value: "geometry", label: t("items.tab.geometry") },
]);

/** The card's own menu: whole-document visibility verbs. */
function openMore(ev: MouseEvent) {
  const r = (ev.currentTarget as HTMLElement).getBoundingClientRect();
  const store = engine.store;
  const bodies = store.buildState.result?.bodies ?? [];
  const anyHidden = bodies.some((b) => !store.isBodyVisible(b.id));
  contextMenu(r.left, r.top - 8, [
    {
      label: t("items.more.hideSelected"),
      disabled: !engine.viewport.getSelectedBodies().length,
      onClick: () => engine.handleAction("hide-selected"),
    },
    {
      label: t("items.more.showHidden"),
      disabled: !anyHidden,
      onClick: () => engine.handleAction("show-all-bodies"),
    },
    {
      label: t("items.more.invert"),
      disabled: !bodies.length,
      onClick: () => store.setBodiesVisibility(new Map(bodies.map((b) => [b.id, !store.isBodyVisible(b.id)]))),
    },
  ]);
}
const store = engine.store;
const selection = useSelectionStore();
const browser = useBrowserStore();
const root = useTemplateRef<HTMLElement>("root");
const shell = useShellStore();

// The filter is plain module state (ui/browserFilter.ts stays Vue-free for the headless suite), so it is mirrored here.
const filter = ref(getBrowserFilter());
const offFilter = onBrowserFilterChange(() => {
  filter.value = getBrowserFilter();
});
onUnmounted(offFilter);

const filterOptions = computed(() => BROWSER_FILTERS.map((f) => ({ value: f.id, label: f.label })));

/** The lists whose eyes paint together: a drag started on a sketch's eye shows
 *  or hides sketches and nothing else. Element and assembly heads are bodies. */
type VisCategory = "bodies" | "sketches" | "planes" | "datums";

/** What a row's eye stands for. `key` is a body or feature id, or `g:<collapse key>` for a folder head standing for
 *  every body in `ids`. */
interface VisTag {
  category: VisCategory;
  key: string;
  ids?: readonly string[];
}

type SelectionTag =
  | { kind: "body"; id: string }
  | { kind: "bodies"; ids: readonly string[] }
  | { kind: "feature"; id: string }
  | { kind: "featureRow"; id: string; ids: readonly string[]; singleEdit?: boolean | undefined }
  | { kind: "pickedRow"; key: string };

interface FolderNode {
  kind: "folder";
  k: string; // v-for key
  key: string; // collapse key
  label: string;
  icon: string;
  count: number;
  depth: number;
  collapsed: boolean;
  visible?: boolean | undefined;
  vis?: VisTag | undefined;
  eyeDown?: ((e: PointerEvent) => void) | undefined;
  toggleVis?: (() => void) | undefined;
  eyeOver?: (() => void) | undefined;
  /** An element's id: what a programmatic rename aims at, see TreeFolder. */
  id?: string | undefined;
  rename?: ((name: string) => void) | undefined;
  remove?: (() => void) | undefined;
  extraMenu?: (() => CtxItem[]) | undefined;
  dragStart?: (() => void) | undefined;
  acceptDrop?: (() => boolean) | undefined;
  dropHere?: (() => void) | undefined;
  activate?: ((e: MouseEvent) => void) | undefined;
  selected?: boolean | undefined;
  selection?: SelectionTag | undefined;
  toggle: () => void;
}
interface RowNode {
  kind: "row";
  k: string;
  depth: number;
  label: string;
  icon: string;
  id?: string | undefined;
  swatch?: string | undefined;
  dim?: boolean | undefined;
  selected?: boolean | undefined;
  selection?: SelectionTag | undefined;
  error?: boolean | undefined;
  suppressed?: boolean | undefined;
  visible?: boolean | undefined;
  vis?: VisTag | undefined;
  eyeDown?: ((e: PointerEvent) => void) | undefined;
  toggleVis?: (() => void) | undefined;
  eyeOver?: (() => void) | undefined;
  title?: string | undefined;
  activate?: ((e: MouseEvent) => void) | undefined;
  edit?: (() => void) | undefined;
  rename?: ((name: string) => void) | undefined;
  remove?: (() => void) | undefined;
  extraMenu?: (() => CtxItem[]) | undefined;
  dragStart?: (() => void) | undefined;
  acceptDrop?: (() => boolean) | undefined;
  dropHere?: (() => void) | undefined;
}
interface EmptyNode {
  kind: "empty";
  k: string;
  text: string;
}
/** A section some plugin contributed, drawn as its own component. The panel
 *  places it and knows nothing else about it. */
interface PluginNode {
  kind: "plugin";
  k: string;
  /** The section's name for a screen reader, from its key. */
  label: string;
  component: Component;
}
type TreeNode = FolderNode | RowNode | EmptyNode | PluginNode;

interface CallbackSlot<Args extends unknown[], Result> {
  current: (...args: Args) => Result;
  stable: (...args: Args) => Result;
}

/** Vue skips a keyed child only when its props are unchanged. Node construction
 *  creates fresh closures, so keep the prop identity stable while forwarding to
 *  the newest closure. This is the same freshness guarantee as an ordinary
 *  re-render, without making every unchanged row update with the selected one. */
const callbackSlots = new Map<string, unknown>();
function stableCallback<Args extends unknown[], Result>(
  key: string,
  callback: ((...args: Args) => Result) | undefined,
): ((...args: Args) => Result) | undefined {
  if (!callback) return undefined;
  let slot = callbackSlots.get(key) as CallbackSlot<Args, Result> | undefined;
  if (!slot) {
    const created: CallbackSlot<Args, Result> = {
      current: callback,
      stable: (...args) => created.current(...args),
    };
    slot = created;
    callbackSlots.set(key, created);
  } else slot.current = callback;
  return slot.stable;
}

function stabilizeNodeCallbacks(nodes: readonly TreeNode[]): void {
  const used = new Set<string>();
  const keep = <Args extends unknown[], Result>(
    node: RowNode | FolderNode,
    name: string,
    callback: ((...args: Args) => Result) | undefined,
  ) => {
    const key = `${node.k}:${name}`;
    if (callback) used.add(key);
    return stableCallback(key, callback);
  };

  for (const node of nodes) {
    if (node.kind !== "row" && node.kind !== "folder") continue;
    node.eyeDown = keep(node, "eyeDown", node.eyeDown);
    node.toggleVis = keep(node, "toggleVis", node.toggleVis);
    node.eyeOver = keep(node, "eyeOver", node.eyeOver);
    node.activate = keep(node, "activate", node.activate);
    node.rename = keep(node, "rename", node.rename);
    node.remove = keep(node, "remove", node.remove);
    node.extraMenu = keep(node, "extraMenu", node.extraMenu);
    node.dragStart = keep(node, "dragStart", node.dragStart);
    node.acceptDrop = keep(node, "acceptDrop", node.acceptDrop);
    node.dropHere = keep(node, "dropHere", node.dropHere);
    if (node.kind === "row") node.edit = keep(node, "edit", node.edit);
    else node.toggle = keep(node, "toggle", node.toggle)!;
  }

  for (const key of callbackSlots.keys()) if (!used.has(key)) callbackSlots.delete(key);
}

// The panel reads live engine state directly rather than taking props, so several callbacks consult the viewport or a
// tool.

// A tool waiting for a pick takes the row first.
const treeClick = treeClickDeps(engine);

/** The row's own action, unless a waiting tool takes the click or refuses it.
 *  `pick` is a thunk so a datum is resolved where it stands at click time. */
function viaTool(pick: () => TreePick, own: (e: MouseEvent) => void) {
  return (e: MouseEvent) => {
    if (routeTreeClick(pick(), treeClick) === "row") own(e);
  };
}

/** Double-click: a tool waiting for a pick already took the click before it.
 *  Any other open edit is closed and the row's feature edited instead. */
function editRow(id: string) {
  return () => {
    if (editHeldByPick(engine)) return;
    switchEdit(engine, id);
  };
}

// Every eye goes through setVisibility, one write per gesture step: bodies, sketches and planes hide three different
// ways underneath, so they meet only here.

/** Set each row of `category` in `changes`, as ONE write. */
function setVisibility(category: string, changes: ReadonlyMap<string, boolean>) {
  if (!changes.size) return;
  if (category === "bodies") {
    // One batched store call however many bodies, each call re-renders the whole model. Visibility re-emits the build,
    // so buildVersion carries the refresh.
    const vis = new Map<string, boolean>();
    for (const [key, v] of changes) {
      for (const id of visIndex.value.ids.get(key) ?? [key]) vis.set(id, v);
    }
    store.setBodiesVisibility(vis);
    return;
  }
  if (category === "sketches") {
    for (const [id, v] of changes) store.setSketchVisibility(id, v);
    if (!engine.sketch.active) engine.overlay.update(store.document);
  } else {
    store.setPlanesVisibility(changes);
    engine.syncDatumPlanes();
  }
  browser.bumpView(); // sketch and plane overrides are display-only: the store emits nothing
}

/** Every row of a category with its current state, drawn or not: a body inside a
 *  collapsed folder is still one of the bodies "show only this" hides. */
function visRows(category: VisCategory): Map<string, boolean> {
  const doc = store.document;
  if (category === "bodies") return new Map(bodyList().map((b) => [b.id, store.isBodyVisible(b.id)]));
  if (category === "sketches") {
    return new Map(featuresOf(doc.features, "sketch").map((f) => [f.id, engine.isSketchVisible(f.id)]));
  }
  const kinds = category === "planes" ? ["datumPlane"] : ["datumPoint", "datumAxis"];
  return new Map(doc.features.filter((f) => kinds.includes(f.type)).map((f) => [f.id, store.isPlaneVisible(f.id)]));
}

function showOnly(category: VisCategory, keys: readonly string[]) {
  const changes = new Map([...visRows(category).keys()].map((k) => [k, false]));
  for (const k of keys) changes.set(k, true);
  setVisibility(category, changes);
}

const paint = new VisibilityPaint(setVisibility);

function endPaint() {
  paint.end();
  browser.painting = false;
  window.removeEventListener("pointerup", endPaint);
  window.removeEventListener("pointercancel", endPaint);
  window.removeEventListener("blur", endPaint);
}
onUnmounted(endPaint);

/** A press on an eye: show or hide that row and start painting, or with Alt
 *  show only that row (and put the rest back on a second Alt-click). */
function eyeDown(tag: VisTag, visible: boolean, e: PointerEvent) {
  if (e.altKey) {
    paint.toggleSolo(tag.category, tag.key, visRows(tag.category));
    return;
  }
  paint.begin(tag.category, tag.key, visible);
  browser.painting = true;
  // On the window, not the row: the button usually comes up over some other row,
  // or outside the panel entirely, and the drag has to end wherever it does.
  window.addEventListener("pointerup", endPaint);
  window.addEventListener("pointercancel", endPaint);
  window.addEventListener("blur", endPaint);
}

function eyeOver(tag: VisTag) {
  if (paint.active) paint.over(tag.category, tag.key, visIndex.value.order.get(tag.category) ?? []);
}

/** The eye fields of a node that shows or hides as `tag`. */
function eye(tag: VisTag, visible: boolean) {
  return {
    vis: tag,
    visible,
    eyeDown: (e: PointerEvent) => eyeDown(tag, visible, e),
    eyeOver: () => eyeOver(tag),
    // A click that no pointer pressed: the keyboard, a screen reader, a script.
    // It shows or hides the one row, as a press would, and paints nothing.
    toggleVis: () => {
      paint.begin(tag.category, tag.key, visible);
      paint.end();
    },
  };
}

function exportSketch(id: string, format: "dxf" | "svg") {
  void exportModel(store, engine.geometry, [], sketchFlatSource(store, id), format);
}

/** The Visibility submenu for `keys`, the same for every list: show or hide the
 *  lot when there are several, show only them, or bring the whole list back. */
function visibilityMenu(category: VisCategory, keys: readonly string[]): CtxItem {
  const n = keys.length;
  const children: CtxItem[] = [];
  if (n > 1) {
    children.push({
      label: t("items.vis.showThese", { n }),
      onClick: () => setVisibility(category, new Map(keys.map((k) => [k, true]))),
    });
    children.push({
      label: t("items.vis.hideThese", { n }),
      onClick: () => setVisibility(category, new Map(keys.map((k) => [k, false]))),
    });
  }
  children.push({ label: t("items.vis.showOnly", { n }), onClick: () => showOnly(category, keys) });
  children.push({
    label: t("items.vis.showAll", { what: category }),
    onClick: () => setVisibility(category, new Map([...visRows(category).keys()].map((k) => [k, true]))),
  });
  return { label: t("items.vis.title"), children };
}

/** Click, Ctrl-click or Shift-click a body row. The run is over the body rows as
 *  drawn; the selection itself goes to the viewport, which owns it. */
function selectBody(id: string, e: MouseEvent) {
  const order = (visIndex.value.order.get("bodies") ?? []).filter((k) => !k.startsWith("g:"));
  const next = selectRow(
    { keys: engine.viewport.getSelectedBodies(), anchor: browser.bodyAnchor },
    order,
    id,
    modsOf(e),
  );
  browser.bodyAnchor = next.anchor;
  engine.viewport.setSelectedBodies([...next.keys]); // fires back into browser.selectedBodyIds
}

/** Click a folder: its bodies and everything nested under it, see selectGroup. */
function selectFolder(ids: readonly string[], e: MouseEvent) {
  const next = selectGroup(engine.viewport.getSelectedBodies(), ids, modsOf(e));
  browser.bodyAnchor = null;
  engine.viewport.setSelectedBodies(next);
}

/** Click, Ctrl-click or Shift-click a row of a feature list (sketches, planes, datums, the origin). The run is over
 *  that list as drawn. */
function selectRowIn(order: readonly string[], id: string, e: MouseEvent) {
  clickFeatureRow(engine, order, id, e);
}

/** The rows a menu or delete on `id` covers, kept to the one list: a mixed selection acts on each list separately. */
function targetsIn(ids: readonly string[], id: string): string[] {
  const here = new Set(ids);
  return actOnSelection(selection.rows.keys, id).filter((target) => here.has(target));
}

/** The per-body list the panel renders: the rebuild's own bodies, or a single
 *  implicit body when the backend sent no body metadata but a solid exists. */
function bodyList(): { id: string; name: string; nodeRef?: string }[] {
  const result = store.buildState.result;
  if (result?.bodies?.length) {
    return result.bodies.map((b) => ({
      id: b.id,
      name: b.name,
      ...(b.nodeRef !== undefined ? { nodeRef: b.nodeRef } : {}),
    }));
  }
  return (result?.mesh.positions.length ?? 0) > 0 ? [{ id: "body1", name: "Body1" }] : [];
}

/** Elements live in the store, not the document useDocValue hands out (a display overlay like body names), so they are
 *  read fresh here and their setters re-emit the build. */
function bodyTree(doc: CadDocument) {
  return buildBodyTree(bodyList(), importTrees(doc), store.bodyElements, store.bodyElementMap());
}

/** body id -> enclosing folder keys, so a programmatic rename can open the chain first. Read only on a rename. */
const bodyAncestors = useDocValue((doc) => {
  engine.bridge.buildVersion.value;
  return bodyTree(doc).ancestors;
});

/** The whole selection when the grabbed row is in it, else just that row, as in every file manager: organising an
 *  import moves hundreds of parts. */
function actOn(bodyId: string): string[] {
  return actOnSelection(browser.selectedBodyIds, bodyId);
}

/** Puts `ids` in a new element and starts naming it. Two writes, both display overlays and not undoable, so nothing
 *  needs to be atomic. */
function fileIntoNewElement(ids: readonly string[], parent: string | null = null) {
  const id = store.addElement(undefined, parent);
  if (ids.length) store.setBodiesElement(ids, id);
  browser.expand("f:Bodies");
  for (const key of ancestryOf(store.bodyElements, id)) browser.expand(`e:${key}`);
  browser.beginRename(id);
}

function moveBodiesMenu(ids: readonly string[], from: string | undefined): CtxItem {
  return elementMoveMenu(store.bodyElements, ids, from, {
    toNew: () => fileIntoNewElement(ids),
    to: (element) => store.setBodiesElement(ids, element),
  });
}

/** The menu on an imported assembly's folder head, keyed "n:<featureId>/<node>". */
function assemblyMenu(key: string): CtxItem[] {
  const slash = key.lastIndexOf("/");
  if (!key.startsWith("n:") || slash < 0) return [];
  const featureId = key.slice(2, slash);
  const feature = store.document.features.find(
    (f): f is Extract<Feature, { type: "import" }> => f.id === featureId && f.type === "import",
  );
  if (!feature) return [];
  return [
    importColorMenu(store.importColorSource(featureId), (source) => {
      store.setImportColorSource(featureId, source);
      void adoptImportedColors(store, featureId, feature);
    }),
  ];
}

/** "Move to element" for an element itself. Its own subtree is left out, offering a move only to refuse it lies. */
function moveElementMenu(id: string): CtxItem {
  const inside = store.elementSubtree(id);
  const rows: CtxItem[] = [
    {
      label: t("items.move.topLevel"),
      disabled: store.bodyElements.find((e) => e.id === id)?.parent === undefined,
      onClick: () => store.setElementParent(id, null),
    },
  ];
  for (const e of store.bodyElements) {
    if (inside.has(e.id)) continue;
    rows.push({
      label: elementPath(store.bodyElements, e.id),
      onClick: () => store.setElementParent(id, e.id),
    });
  }
  return { label: t("items.move.to"), children: rows };
}

/** Dropping bodies onto another body groups them: into the target's element if it has one, else a new element holding
 *  both. People reach for this before they find Move to element. */
function dropOntoBody(targetId: string) {
  const d = browser.drag;
  browser.endDrag();
  if (!d || d.kind !== "bodies") return;
  const ids = d.ids.filter((id) => id !== targetId);
  if (!ids.length) return;
  const el = store.bodyElementOf(targetId);
  if (el) store.setBodiesElement(ids, el);
  else fileIntoNewElement([targetId, ...ids]);
}

/** Would dropping the in-flight drag onto this body do anything? Only a body
 *  drag that is not just the target itself. */
function canDropOntoBody(targetId: string): boolean {
  const d = browser.drag;
  return !!d && d.kind === "bodies" && d.ids.some((id) => id !== targetId);
}

/** Takes the in-flight drag into `element` (null is the top level). Both drop targets land here so they cannot drift
 *  apart. */
function dropInto(element: string | null) {
  const d = browser.drag;
  browser.endDrag();
  if (!d) return;
  if (d.kind === "bodies") store.setBodiesElement(d.ids, element);
  else store.setElementParent(d.id, element);
}

/** Refuses a folder onto itself or its own subtree here, not on the drop, so the row never lights up as a target it
 *  will reject. */
function canDropInto(element: string | null): boolean {
  const d = browser.drag;
  if (!d) return false;
  if (d.kind === "bodies") return true;
  return element === null ? true : !store.elementSubtree(d.id).has(element);
}

/** The plugin sections, mirrored so the node list re-runs when one starts or stops: the registry is Vue-free for the
 *  headless suite. */
const sections = shallowRef(contributedBrowserSections());
const stopContrib = onContribChange(() => {
  sections.value = contributedBrowserSections();
});
onUnmounted(stopContrib);

/** The whole panel as a flat list. Reads docVersion, buildVersion and the view tick first and unconditionally, see
 *  app/useDoc.ts. */
const structuralNodes = useDocValue((doc): TreeNode[] => {
  engine.bridge.buildVersion.value; // bodies, body names, body colours
  browser.viewTick; // sketch + plane visibility, which the store does not emit

  // A hidden section is not BUILT, not built-then-dropped: under "Sketches" the
  // body list, the assembly walk and the palette are all work with no output.
  const show = (s: BrowserSection) => sectionVisible(filter.value, s);

  const errId = store.buildState.heldRefusal ? null : store.buildState.errorFeatureId;
  const bodies = bodyList();
  const sketches = featuresOf(doc.features, "sketch");
  const datums = featuresOf(doc.features, "datumPlane");
  const out: TreeNode[] = [];
  // Whether anything claims this document's bodies have colours. The swatch on a
  // body row is drawn only when something does; see bodyRow below.
  const paintedBodies = contributedPalette().length > 0;

  /** Counts come from the source; collapsed sections never construct their rows. */
  // `id` is English and keys the collapse state, so a language switch keeps what is folded.
  const folder = <T,>(
    id: string,
    label: string,
    icon: string,
    source: readonly T[],
    row: (value: T, index: number) => RowNode,
    empty = "",
  ) => {
    const key = `f:${id}`;
    const collapsed = browser.isCollapsed(key);
    out.push({
      kind: "folder",
      k: key,
      key,
      label,
      icon,
      count: source.length,
      depth: 0,
      collapsed,
      toggle: () => browser.toggle(key),
    });
    if (collapsed) return;
    if (!source.length) {
      if (empty) out.push({ kind: "empty", k: `${key}:empty`, text: empty });
      return;
    }
    out.push(...source.map(row));
  };

  if (show("origin"))
    folder("Origin", t("items.folder.origin"), "origin", BASE_PLANES, (p) => ({
      kind: "row" as const,
      k: `o:${p}`,
      depth: 1,
      label: t("items.origin.plane", { plane: p }),
      icon: "plane",
      dim: true,
      selected: false,
      selection: { kind: "pickedRow", key: `o:${p}` },
      activate: viaTool(
        () => ({ kind: "basePlane", plane: p }),
        (e) => {
          const mods = modsOf(e);
          if (mods.toggle || mods.range) selectRowIn(["o:XY", "o:XZ", "o:YZ"], `o:${p}`, e);
          else sketchOnPlane(engine, { kind: "basePlane", plane: p });
        },
      ),
      title: fmtKeys(t("items.origin.tip", { plane: p })),
    }));

  if (datums.length && show("planes")) {
    const datumIds = datums.map((datum) => datum.id);
    folder("Planes", t("items.folder.planes"), "plane", datums, (f, i) => {
      return {
        kind: "row" as const,
        k: `p:${f.id}`,
        depth: 1,
        label: datumPlaneName(f, i),
        icon: "plane",
        selected: false,
        selection: { kind: "featureRow", id: f.id, ids: datumIds },
        error: errId === f.id,
        suppressed: store.isSuppressed(f.id),
        ...eye({ category: "planes", key: f.id }, store.isPlaneVisible(f.id)),
        activate: viaTool(
          () => featurePick(engine, f),
          (e) => selectRowIn(datumIds, f.id, e),
        ),
        extraMenu: () => {
          const targets = targetsIn(datumIds, f.id);
          const many = targets.length > 1;
          return [
            many
              ? { label: t("items.plane.cutAllOne"), disabled: true }
              : { label: t("items.plane.cutAll"), onClick: () => void engine.starters.startCutByPlane(f.id) },
            visibilityMenu("planes", targets),
            ...(many ? [{ label: t("items.plane.renameOne"), disabled: true }] : []),
          ];
        },
        rename: (name: string) => store.updateFeature(f.id, { name } as Partial<Feature>),
        remove: () => deleteRows(engine, targetsIn(datumIds, f.id)),
        title: fmtKeys(t("items.plane.tip")),
      };
    });
  }

  // Datum points and axes build no body, so they sit with the planes under the same filter, each with its own mark.
  const refGeom = doc.features.filter(
    (f): f is Extract<Feature, { type: "datumPoint" | "datumAxis" }> =>
      f.type === "datumPoint" || f.type === "datumAxis",
  );
  if (refGeom.length && show("planes")) {
    const refGeomIds = refGeom.map((datum) => datum.id);
    folder("Datums", t("items.folder.datums"), "datumPoint", refGeom, (f, i) => {
      return {
        kind: "row" as const,
        k: `d:${f.id}`,
        depth: 1,
        label: f.name || (f.type === "datumAxis" ? `Axis${i + 1}` : `Point${i + 1}`),
        icon: f.type === "datumAxis" ? "datumAxis" : "datumPoint",
        selected: false,
        selection: { kind: "featureRow", id: f.id, ids: refGeomIds },
        error: errId === f.id,
        suppressed: store.isSuppressed(f.id),
        ...eye({ category: "datums", key: f.id }, store.isPlaneVisible(f.id)),
        activate: viaTool(
          () => featurePick(engine, f),
          (e) => selectRowIn(refGeomIds, f.id, e),
        ),
        extraMenu: () => {
          const targets = targetsIn(refGeomIds, f.id);
          return [
            visibilityMenu("datums", targets),
            ...(targets.length > 1 ? [{ label: t("items.datum.renameOne"), disabled: true }] : []),
          ];
        },
        rename: (name: string) => store.updateFeature(f.id, { name } as Partial<Feature>),
        remove: () => deleteRows(engine, targetsIn(refGeomIds, f.id)),
        title: fmtKeys(t("items.datum.tip")),
      };
    });
  }

  // Plugin sections go between the structure and the bodies, the one that exists is about the bodies. A section with no
  // filter section of its own is always shown, rather than vanishing under a filter nobody told it about.
  for (const { key, section } of sections.value) {
    if (section.filter && isBrowserSection(section.filter) && !show(section.filter)) continue;
    out.push({ kind: "plugin", k: `x:${key}`, label: sectionName(section.key), component: section.component });
  }

  const scanIds = new Set((store.buildState.result?.bodies ?? []).filter((b) => b.scan).map((b) => b.id));
  const labels = bodyLabels(store.buildState.result?.bodies ?? [], (id) => store.bodyName(id));
  const bodyRow = (b: BodyRef, depth: number): RowNode => {
    // The slot swatch shows only while something contributes a body colour menu, a chip nobody can change is a colour
    // nobody chose. The assignment stays in the document either way.
    const slot = paintedBodies ? store.bodyColorSlot(b.id) : undefined;
    // The palette slot wins for the chip, as on the model: a slot is a deliberate print choice, a material is usually
    // what the import said.
    const chip = (slot != null ? store.colorPalette[slot]?.color : undefined) ?? store.bodyMaterialOf(b.id)?.color;
    return {
      kind: "row",
      k: `b:${b.id}`,
      id: b.id,
      depth,
      label: labels.get(b.id) ?? store.bodyName(b.id) ?? b.name,
      icon: scanIds.has(b.id) ? "scan" : "body",
      ...(chip ? { swatch: chip } : {}),
      selected: false,
      selection: { kind: "body", id: b.id },
      ...eye({ category: "bodies", key: b.id }, store.isBodyVisible(b.id)),
      activate: viaTool(
        () => ({ kind: "body", id: b.id }),
        (e) => selectBody(b.id, e),
      ),
      extraMenu: () => [
        moveBodiesMenu(actOn(b.id), store.bodyElementOf(b.id)),
        materialMenu(store.materialLibrary, actOn(b.id), store.bodyMaterialId(b.id), (m) =>
          store.setBodiesMaterial(actOn(b.id), m),
        ),
        visibilityMenu("bodies", actOn(b.id)),
        ...bodyExtraMenu(b.id),
      ],
      dragStart: () => browser.startDrag({ kind: "bodies", ids: actOn(b.id) }),
      acceptDrop: () => canDropOntoBody(b.id),
      dropHere: () => dropOntoBody(b.id),
      rename: (name: string) => store.setBodyName(b.id, name),
      remove: () => store.removeBodies(actOn(b.id)),
      title: fmtKeys(t("items.body.tip")),
    };
  };

  /** One folder and everything under it. An assembly node with one body and no children is emitted as that body's
   *  row, but an element never collapses, it is a folder the user made on purpose. */
  const groupNode = (g: TreeGroup, depth: number) => {
    if (g.kind === "assembly" && g.children.length === 0 && g.bodies.length === 1) {
      out.push(bodyRow(g.bodies[0]!, depth));
      return;
    }
    const ids = collectGroupBodyIds(g);
    const anyVisible = ids.some((id) => store.isBodyVisible(id));
    const collapsed = browser.isCollapsed(g.key);
    const element = g.kind === "element" ? g.id! : null;
    out.push({
      kind: "folder",
      k: g.key,
      key: g.key,
      label: g.label,
      icon: g.kind === "element" ? "element" : "assembly",
      count: g.total,
      depth,
      collapsed,
      toggle: () => browser.toggle(g.key),
      activate: viaTool(
        () => ({ kind: "bodies", ids }),
        (e) => selectFolder(ids, e),
      ),
      selected: false,
      selection: { kind: "bodies", ids },
      // The head's eye stands for every body under it, see setVisibility. Its Visibility menu is the eye's Alt click
      // for keys.
      ...eye({ category: "bodies", key: `g:${g.key}`, ids }, anyVisible),
      // The rest is an element's. An assembly node is a fact about a file, so it gets none of it.
      ...(element
        ? {
            id: element,
            rename: (name: string) => store.renameElement(element, name),
            remove: () => store.removeElement(element),
            extraMenu: () => [
              { label: t("items.element.newInside"), onClick: () => fileIntoNewElement([], element) },
              ...(ids.length ? [moveBodiesMenu(ids, element), visibilityMenu("bodies", ids)] : []),
              moveElementMenu(element),
              { separator: true, label: "" },
            ],
            dragStart: () => browser.startDrag({ kind: "element", id: element }),
            acceptDrop: () => canDropInto(element),
            dropHere: () => dropInto(element),
          }
        : { extraMenu: () => [...assemblyMenu(g.key), ...(ids.length ? [visibilityMenu("bodies", ids)] : [])] }),
    });
    if (collapsed) return;
    for (const c of g.children) groupNode(c, depth + 1);
    for (const b of g.bodies) out.push(bodyRow(b, depth + 1));
  };

  if (show("bodies")) {
    const collapsed = browser.isCollapsed("f:Bodies");
    out.push({
      kind: "folder",
      k: "f:Bodies",
      key: "f:Bodies",
      label: t("items.folder.bodies"),
      icon: "body",
      count: bodies.length,
      depth: 0,
      collapsed,
      toggle: () => browser.toggle("f:Bodies"),
      extraMenu: () => [{ label: t("items.element.new"), onClick: () => fileIntoNewElement([]) }],
      // Dropping onto Bodies is the way out of a folder, or a misfiled part could never return to the top level by drag.
      acceptDrop: () => canDropInto(null),
      dropHere: () => dropInto(null),
    });
    if (!collapsed) {
      const tree = bodyTree(doc);
      if (!tree.groups.length && !tree.loose.length) {
        out.push({ kind: "empty", k: "f:Bodies:empty", text: t("items.empty.bodies") });
      }
      for (const n of tree.groups) groupNode(n, 1);
      for (const b of tree.loose) out.push(bodyRow(b, 1));
    }
  }

  // Joints sit with the bodies they hold together, and selecting one raises its handles on the mate axis.
  const joints = doc.features.filter((f): f is Extract<Feature, { type: "joint" }> => f.type === "joint");
  if (joints.length && show("bodies")) {
    const nameOf = (id: string | undefined) => bodies.find((b) => b.id === id)?.name ?? id ?? "?";
    folder("Joints", t("items.folder.joints"), "assembly", joints, (f, i) => ({
      kind: "row" as const,
      k: `j:${f.id}`,
      depth: 1,
      label: f.name || `${nameOf(f.moving)} → ${nameOf(f.to?.body)}`,
      icon: "assembly",
      selected: false,
      selection: { kind: "feature", id: f.id },
      error: errId === f.id,
      suppressed: store.isSuppressed(f.id),
      activate: viaTool(
        () => ({ kind: "feature", id: f.id }),
        () => engine.selectFeature(f.id),
      ),
      edit: editRow(f.id),
      rename: (name: string) => store.updateFeature(f.id, { name } as Partial<Feature>),
      remove: () => deleteRows(engine, [f.id]),
      title: t("items.joint.tip", { n: i + 1 }),
    }));
  }

  // Mechanisms follow the joints, and double-click raises the drive's handle as from the timeline.
  const mechanisms = doc.features.filter((f): f is Extract<Feature, { type: "mechanism" }> => f.type === "mechanism");
  if (mechanisms.length && show("bodies")) {
    const nameOf = (id: string | undefined) => bodies.find((b) => b.id === id)?.name ?? id ?? "?";
    folder("Mechanisms", t("items.folder.mechanisms"), "mechanism", mechanisms, (f, i) => ({
      kind: "row" as const,
      k: `m:${f.id}`,
      depth: 1,
      label: f.name || `Mechanism ${i + 1}`,
      icon: "mechanism",
      selected: false,
      selection: { kind: "feature", id: f.id },
      error: errId === f.id,
      suppressed: store.isSuppressed(f.id),
      activate: viaTool(
        () => ({ kind: "feature", id: f.id }),
        () => engine.selectFeature(f.id),
      ),
      edit: editRow(f.id),
      rename: (name: string) => store.updateFeature(f.id, { name } as Partial<Feature>),
      remove: () => deleteRows(engine, [f.id]),
      title: t("items.mechanism.tip", { n: i + 1, ground: nameOf(f.ground) }),
    }));
  }

  if (show("sketches")) {
    const sketchIds = sketches.map((sketch) => sketch.id);
    folder(
      "Sketches",
      t("items.folder.sketches"),
      "sketch",
      sketches,
      (f, i) => {
        return {
          kind: "row" as const,
          k: `s:${f.id}`,
          depth: 1,
          label: f.name || `Sketch${i + 1}`,
          icon: "sketch",
          selected: false,
          selection: { kind: "featureRow", id: f.id, ids: sketchIds, singleEdit: true },
          error: errId === f.id,
          suppressed: store.isSuppressed(f.id),
          ...eye({ category: "sketches", key: f.id }, engine.isSketchVisible(f.id)),
          activate: viaTool(
            () => ({ kind: "sketch", id: f.id }),
            (e) => selectRowIn(sketchIds, f.id, e),
          ),
          edit: editRow(f.id),
          extraMenu: () => {
            const targets = targetsIn(sketchIds, f.id);
            const many = targets.length > 1;
            const one = (label: string, onClick: () => void): CtxItem =>
              many ? { label: t("items.sketch.selectOne", { label }), disabled: true } : { label, onClick };
            return [
              visibilityMenu("sketches", targets),
              one(t("items.sketch.exportDxf"), () => exportSketch(f.id, "dxf")),
              one(t("items.sketch.exportSvg"), () => exportSketch(f.id, "svg")),
              ...(many ? [{ label: t("items.sketch.editOne"), disabled: true }] : []),
              ...(many ? [{ label: t("items.sketch.renameOne"), disabled: true }] : []),
            ];
          },
          rename: (name: string) => store.updateFeature(f.id, { name } as Partial<Feature>),
          remove: () => deleteRows(engine, targetsIn(sketchIds, f.id)),
          title: fmtKeys(t("items.sketch.tip")),
        };
      },
      t("items.empty.sketches"),
    );
  }

  stabilizeNodeCallbacks(out);
  return out;
});

/** Selection changes far more often than document structure. Keep them out of
 *  the expensive builder above: this pass only scans the already-built nodes
 *  and clones the handful that are selected. */
const nodes = computed<TreeNode[]>(() => {
  const bodies = new Set(browser.selectedBodyIds);
  const picked = new Set(selection.rows.keys);
  const feature = selection.featureId;
  const pickedInList = new Map<readonly string[], number>();
  const pickedCount = (ids: readonly string[]) => {
    const held = pickedInList.get(ids);
    if (held !== undefined) return held;
    const count = ids.reduce((n, id) => n + Number(picked.has(id)), 0);
    pickedInList.set(ids, count);
    return count;
  };
  return structuralNodes.value.map((node) => {
    if ((node.kind !== "row" && node.kind !== "folder") || !node.selection) return node;
    const tag = node.selection;
    let selected = false;
    if (tag.kind === "body") selected = bodies.has(tag.id);
    else if (tag.kind === "bodies") selected = tag.ids.length > 0 && tag.ids.every((id) => bodies.has(id));
    else if (tag.kind === "feature") selected = feature === tag.id;
    else if (tag.kind === "featureRow") {
      selected = feature === tag.id || picked.has(tag.id);
      const many = picked.has(tag.id) && pickedCount(tag.ids) > 1;
      if (many) return { ...node, selected, rename: undefined, ...(tag.singleEdit ? { edit: undefined } : {}) };
    } else selected = picked.has(tag.key);
    return selected ? { ...node, selected: true } : node;
  });
});

const emptySections = ref<ReadonlySet<string>>(new Set());
function setSectionEmpty(k: string, empty: boolean) {
  if (emptySections.value.has(k) === empty) return;
  const next = new Set(emptySections.value);
  if (empty) next.add(k);
  else next.delete(k);
  emptySections.value = next;
}
const treeItems = computed(() =>
  itemsTreeMeta(
    nodes.value.map((n) => (n.kind === "plugin" && emptySections.value.has(n.k) ? { ...n, empty: true } : n)),
  ),
);

function reorderRow(key: string, delta: -1 | 1) {
  const list = nodes.value;
  const n = list.find((x) => x.k === key);
  if (!n || (n.kind !== "row" && n.kind !== "folder")) return;
  const m = itemsMove(list, key, delta);
  if (m.kind === "fixed") return announce(t("items.move.fixed", { name: n.label }));
  if (m.kind === "end") {
    const head = list
      .slice(0, list.indexOf(n))
      .reverse()
      .find((x): x is FolderNode => x.kind === "folder");
    return announce(
      t("items.move.end", {
        name: n.label,
        where: delta < 0 ? "first" : "last",
        folder: head?.label ?? t("items.title"),
      }),
    );
  }
  store.moveFeature(
    m.id,
    store.document.features.findIndex((f) => f.id === m.sibling),
  );
  announce(t("items.move.done", { name: n.label, where: delta < 0 ? "above" : "below", other: m.label }));
}

/** The Tab stop rests on the first selected row, so Tab into the tree lands where the user was. */
const activeKey = computed(
  () => nodes.value.find((n) => (n.kind === "row" || n.kind === "folder") && n.selected)?.k ?? null,
);

/** Each category's eyes in drawn order (what a paint drag fills and a Shift-click run measures), plus the bodies behind
 *  each folder head. Derived from the node list so it cannot disagree with the screen. */
const visIndex = computed(() => {
  const order = new Map<VisCategory, string[]>();
  const ids = new Map<string, readonly string[]>();
  for (const n of nodes.value) {
    if ((n.kind !== "row" && n.kind !== "folder") || !n.vis) continue;
    let list = order.get(n.vis.category);
    if (!list) order.set(n.vis.category, (list = []));
    list.push(n.vis.key);
    if (n.vis.ids) ids.set(n.vis.key, n.vis.ids);
  }
  return { order, ids };
});

// "Rename…" on the viewport's body menu: open the Bodies folder and every
// enclosing assembly node so the row is on screen, then let the row that owns
// the id start its own edit (TreeRow watches the same field).
watch(
  () => browser.pendingRenameId,
  (id) => {
    if (!id) return;
    browser.expand("f:Bodies");
    for (const key of bodyAncestors.value.get(id) ?? []) browser.expand(key);
  },
);

useWheelScroll(root);
</script>

<template>
  <aside id="browser" class="float-card" aria-labelledby="browser-heading">
    <div class="float-card-head" data-keeps-delete>
      <h2 id="browser-heading" class="float-card-title">{{ t("items.title") }}</h2>
      <IconButton
        class="float-card-close"
        icon="close"
        size="md"
        variant="plain"
        :icon-size="14"
        :tip="t('items.hide')"
        :keys="chordsOf('items')"
        @click="shell.setItems(false)"
      />
    </div>
    <Tabs v-model="browser.itemsTab" class="browser-tabs" :label="t('items.pages')" :tabs="PAGES" :panels="pages" />
    <!-- v-show keeps the tree's watchers and scroll, and the list costs nothing until its tab shows. -->
    <div v-show="browser.itemsTab === 'items'" class="browser-page" v-bind="tabPanelAttrs(pages, 'items')">
      <div class="browser-title">
        <Select
          id="browser-filter"
          class="browser-filter"
          :label="t('items.filter.label')"
          :tip="t('items.filter.label')"
          :model-value="filter"
          :options="filterOptions"
          @update:model-value="setBrowserFilter"
        />
      </div>
      <div ref="root" class="float-card-body">
        <Tree
          :label="t('items.title')"
          multiselectable
          :items="treeItems"
          :active-key="activeKey"
          @reorder="reorderRow"
        >
          <template v-for="n in nodes" :key="n.k">
            <TreeFolder
              v-if="n.kind === 'folder'"
              :tree-key="n.k"
              :data-key="n.key"
              :label="n.label"
              :icon="n.icon"
              :count="n.count"
              :depth="n.depth"
              :collapsed="n.collapsed"
              :visible="n.visible"
              :eye-down="n.eyeDown"
              :toggle-vis="n.toggleVis"
              :eye-over="n.eyeOver"
              :id="n.id"
              :rename="n.rename"
              :remove="n.remove"
              :extra-menu="n.extraMenu"
              :drag-start="n.dragStart"
              :accept-drop="n.acceptDrop"
              :drop-here="n.dropHere"
              :activate="n.activate"
              :selected="n.selected"
              @toggle="n.toggle"
            />
            <TreeRow
              v-else-if="n.kind === 'row'"
              :tree-key="n.k"
              :label="n.label"
              :icon="n.icon"
              :depth="n.depth"
              :id="n.id"
              :swatch="n.swatch"
              :dim="n.dim"
              :selected="n.selected"
              :error="n.error"
              :suppressed="n.suppressed"
              :visible="n.visible"
              :title="n.title"
              :activate="n.activate"
              :eye-down="n.eyeDown"
              :toggle-vis="n.toggleVis"
              :eye-over="n.eyeOver"
              :edit="n.edit"
              :rename="n.rename"
              :remove="n.remove"
              :extra-menu="n.extraMenu"
              :drag-start="n.dragStart"
              :accept-drop="n.acceptDrop"
              :drop-here="n.dropHere"
            />
            <TreeItem
              v-else-if="n.kind === 'empty'"
              class="empty-state tree-child"
              :item-key="n.k"
              :label="n.text"
              :selectable="false"
              >{{ n.text }}</TreeItem
            >

            <!-- A section some plugin added. It draws its own rows, decides its own visibility and is unmounted when
                 its capability stops. A tree may own only rows, so the section sits in a row named by it, and in none
                 while it draws nothing. -->
            <PluginSectionItem
              v-else
              :item-key="n.k"
              :label="n.label"
              :component="n.component"
              @empty="setSectionEmpty(n.k, $event)"
            />
          </template>
        </Tree>
      </div>
    </div>
    <GeometryList
      v-if="browser.itemsTab === 'geometry'"
      class="browser-page"
      v-bind="tabPanelAttrs(pages, 'geometry')"
    />
    <div class="float-card-foot" data-keeps-delete>
      <span class="float-card-spacer"></span>
      <IconButton
        class="float-card-more"
        icon="more"
        size="md"
        variant="plain"
        :icon-size="18"
        :tip="t('items.more.tip')"
        @click="openMore($event)"
      />
    </div>
  </aside>
</template>
