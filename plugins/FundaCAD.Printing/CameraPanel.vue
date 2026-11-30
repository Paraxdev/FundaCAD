<script setup lang="ts">
// Snapshots come through the app's local-network request as JPEG data: URLs (CSP img-src allows data:), so this only
// ever sets img.src. The poller is tied to the component's lifetime, since onUnmounted cannot be missed.

import { ref, watch } from "vue";
import { cameraPanel } from "./state";
import { t } from "./lines";
import { toast } from "fundacad";
import { Button, Panel } from "fundacad/ui";
import {
  cameraFailure,
  printerCameraStart,
  printerCameraStop,
  onPrinterCameraFrame,
  onPrinterCameraOffline,
} from "./printerClient";

// Inline, because a plugin has nowhere to ship a stylesheet.
const S = {
  frame: {
    display: "block",
    width: "480px",
    maxWidth: "100%",
    minHeight: "180px",
    objectFit: "contain",
    background: "#111",
  },
  offline: { padding: "8px", color: "#e24a3b", display: "flex", alignItems: "center", gap: "var(--s-3)" },
} as const;

const frame = ref<string | null>(null);
const offline = ref(false);
const reason = ref("");

let unlistenFrame: (() => void) | null = null;
let unlistenOffline: (() => void) | null = null;

async function start(id: string) {
  offline.value = false;
  try {
    await printerCameraStart(id);
  } catch (e) {
    if (cameraPanel.value !== id) return;
    reason.value = cameraFailure(e);
    const line = t("camera.failed", { id, reason: reason.value });
    console.warn(line);
    toast(line, { kind: "warning", source: "printing", silent: true });
    offline.value = true;
  }
}

function attach(id: string) {
  unlistenFrame = onPrinterCameraFrame((e) => {
    if (e.id !== id) return;
    offline.value = false;
    frame.value = e.data_url;
  });
  unlistenOffline = onPrinterCameraOffline((offlineId, why) => {
    if (offlineId !== id) return;
    reason.value = why;
    offline.value = true;
  });
  void start(id);
}

function detach(id: string) {
  printerCameraStop(id);
  unlistenFrame?.();
  unlistenOffline?.();
  unlistenFrame = null;
  unlistenOffline = null;
  frame.value = null;
  offline.value = false;
  reason.value = "";
}

// One watcher covers open, close AND switching printers while open.
watch(
  () => cameraPanel.value,
  (id, prevId) => {
    if (prevId) detach(prevId);
    if (id) attach(id);
  },
  { immediate: true, flush: "sync" },
);
</script>

<template>
  <Panel
    :open="!!cameraPanel"
    :title="cameraPanel ? `Camera, ${cameraPanel}` : 'Camera'"
    title-hidden
    close-on-esc
    @close="cameraPanel = null"
  >
    <div class="measure-title" aria-hidden="true">Camera, {{ cameraPanel }}</div>
    <img
      class="camera-frame"
      :alt="frame ? 'Latest frame from the printer camera' : 'No camera frame yet'"
      :src="frame ?? undefined"
      :style="S.frame"
    />
    <div v-if="offline" class="camera-offline" :style="S.offline">
      <span role="alert">Error: camera unavailable{{ reason ? ` (${reason})` : "" }}</span>
      <Button class="camera-retry" size="sm" @click="cameraPanel && start(cameraPanel)">Retry</Button>
    </div>
    <div class="measure-hint">~1 frame/s · Esc to close</div>
  </Panel>
</template>
