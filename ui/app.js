const state = {
  config: {},
  history: [],
  analyzedMeta: null,
  quality: "1080",
  format: "mp4",
  subtitlesEnabled: true,
  subtitleMode: "burn",
  subtitleStyle: "cinema",
  subtitleSize: "medium",
  activeJobId: null,
  pollTimer: null,
  lastCompletedPath: null,
};

const $ = (sel) => document.querySelector(sel);
const $$ = (sel) => Array.from(document.querySelectorAll(sel));

const LANG_NAMES = {
  en: "English",
  "en-orig": "English (Original)",
  "en-us": "English (US)",
  "en-gb": "English (UK)",
  ja: "Japanese",
  ko: "Korean",
  "zh-hans": "Chinese (Simplified)",
  "zh-hant": "Chinese (Traditional)",
  es: "Spanish",
  fr: "French",
  de: "German",
  pt: "Portuguese",
  ru: "Russian",
  ar: "Arabic",
  it: "Italian",
  hi: "Hindi",
  vi: "Vietnamese",
  th: "Thai",
  id: "Indonesian",
};

async function invoke(cmd, args = {}) {
  try {
    return await window.__TAURI__.core.invoke(cmd, args);
  } catch (err) {
    throw new Error(typeof err === "string" ? err : err?.message || String(err));
  }
}

function toast(msg, isError = false) {
  const el = document.createElement("div");
  el.className = "toast" + (isError ? " error" : "");
  el.textContent = msg;
  $("#toast-container").appendChild(el);
  setTimeout(() => el.remove(), 3800);
}

function formatDuration(sec) {
  const s = Math.floor(Number(sec) || 0);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const rem = s % 60;
  if (h > 0) return `${h}:${String(m).padStart(2, "0")}:${String(rem).padStart(2, "0")}`;
  return `${String(m).padStart(2, "0")}:${String(rem).padStart(2, "0")}`;
}

function formatSize(bytes) {
  if (!bytes) return "0 MB";
  const mb = bytes / (1024 * 1024);
  if (mb >= 1024) return `${(mb / 1024).toFixed(2)} GB`;
  return `${mb.toFixed(1)} MB`;
}

function switchView(name) {
  $$(".ms-tab").forEach((b) => b.classList.toggle("active", b.dataset.view === name));
  $$(".ms-pane").forEach((v) => v.classList.toggle("active", v.id === `view-${name}`));
}

function setActivePill(containerSel, attr, value) {
  $$(containerSel + " .ms-opt").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset[attr] === value);
  });
}

function updateSubtitlePreview() {
  const preview = $("#sub-preview-text");
  preview.className = `sub-preview-text style-${state.subtitleStyle} size-${state.subtitleSize}`;
  $("#burn-style-section").classList.toggle("hidden", state.subtitleMode !== "burn");
}

function syncAudioModeUI() {
  const isAudio = state.quality === "audio" || state.format === "mp3" || state.format === "m4a";
  if (state.quality === "audio" && !["mp3", "m4a"].includes(state.format)) {
    state.format = "mp3";
    setActivePill("#format-group", "format", "mp3");
  } else if (state.quality !== "audio" && ["mp3", "m4a"].includes(state.format)) {
    state.quality = "audio";
    setActivePill("#quality-group", "quality", "audio");
  }
  $("#subtitle-options").classList.toggle("disabled", !state.subtitlesEnabled || isAudio);
}

function setDockState(stage, detail, percent = 0, telemetry = "", tagClass = "") {
  const tag = $("#dock-stage");
  tag.textContent = stage;
  tag.className = "ms-stage-badge" + (tagClass ? ` ${tagClass}` : "");
  $("#dock-detail").textContent = detail;
  $("#dock-telemetry").textContent = telemetry;
  $("#dock-bar").style.width = `${Math.max(0, Math.min(100, percent))}%`;
}

function renderVault() {
  const list = $("#vault-list");
  const badge = $("#vault-badge");
  const items = state.history || [];

  if (items.length > 0) {
    badge.textContent = String(items.length);
    badge.classList.remove("hidden");
  } else {
    badge.classList.add("hidden");
  }

  if (!items.length) {
    list.innerHTML = `<div class="vault-empty">No downloaded videos yet.</div>`;
    return;
  }

  list.innerHTML = "";
  for (const item of items) {
    const row = document.createElement("div");
    row.className = "vault-item";
    const thumbHtml = item.thumbnail
      ? `<img class="vault-thumb" src="${item.thumbnail}" alt="" />`
      : `<div class="vault-thumb"></div>`;
    row.innerHTML = `
      ${thumbHtml}
      <div class="vault-info">
        <h4 title="${(item.title || "").replace(/"/g, "&quot;")}">${item.title || item.file_name}</h4>
        <div class="vault-tags">
          <span>${(item.platform || "web").toUpperCase()}</span>
          <span>${item.quality || "HD"} · ${item.format || "MP4"}</span>
          <span class="cc-tag">${item.subtitles || "No subtitles"}</span>
          <span>${formatSize(item.file_size)}</span>
        </div>
      </div>
      <div class="vault-actions">
        <button class="ms-btn blue sm btn-v-play">Play</button>
        <button class="ms-btn silver sm btn-v-folder">Folder</button>
        <button class="ms-btn silver sm btn-v-del" title="Remove">×</button>
      </div>
    `;
    row.querySelector(".btn-v-play").addEventListener("click", () => openFile(item.file_path));
    row.querySelector(".btn-v-folder").addEventListener("click", () => openFolder(item.file_path));
    row.querySelector(".btn-v-del").addEventListener("click", async () => {
      try {
        const res = await invoke("delete_history", { id: item.id });
        state.history = res.history || [];
        renderVault();
      } catch (e) {
        toast(e.message, true);
      }
    });
    list.appendChild(row);
  }
}

async function loadStatus() {
  try {
    const data = await invoke("get_status");
    state.config = data.config || {};
    state.history = data.history || [];

    $("#diag-ytdlp").textContent = data.ytdlp_version || "Missing";
    const ff = data.ffmpeg || {};
    $("#diag-ffmpeg").textContent = ff.available ? ff.version || "Installed" : "Not Found";
    $("#diag-ffmpeg-path").textContent = ff.dir || "Not found";

    const cfg = state.config;
    $("#output-dir-input").value = cfg.output_dir || "";
    $("#set-output-dir").value = cfg.output_dir || "";

    state.quality = cfg.default_quality || "1080";
    state.format = cfg.default_format || "mp4";
    state.subtitlesEnabled = cfg.default_subtitles_enabled !== false;
    state.subtitleMode = cfg.default_subtitle_mode || "burn";
    state.subtitleStyle = cfg.default_subtitle_style || "cinema";
    state.subtitleSize = cfg.default_subtitle_size || "medium";

    setActivePill("#quality-group", "quality", state.quality);
    setActivePill("#format-group", "format", state.format);
    setActivePill("#sub-mode-group", "submode", state.subtitleMode);
    setActivePill("#sub-style-group", "substyle", state.subtitleStyle);
    setActivePill("#sub-size-group", "subsize", state.subtitleSize);
    $("#subtitles-checkbox").checked = state.subtitlesEnabled;
    $("#cookies-select").value = cfg.default_cookies_browser || "none";
    $("#set-default-quality").value = state.quality;
    $("#set-default-submode").value = state.subtitleMode;

    updateSubtitlePreview();
    syncAudioModeUI();
    renderVault();
  } catch (e) {
    toast("Failed to load status: " + e.message, true);
  }
}

async function analyzeLink() {
  const url = $("#url-input").value.trim();
  if (!url) {
    toast("Paste a video URL first.", true);
    return;
  }
  const btn = $("#btn-analyze");
  btn.disabled = true;
  btn.textContent = "Checking...";
  setDockState("CHECKING", "Fetching video details and CC subtitles...", 18, "", "running");

  try {
    const res = await invoke("analyze_url", {
      url,
      cookiesBrowser: $("#cookies-select").value,
    });
    const meta = res.meta;
    state.analyzedMeta = meta;

    $("#preview-empty").classList.add("hidden");
    $("#preview-loaded").classList.remove("hidden");
    $("#hero-thumb").src = meta.thumbnail || "";
    $("#hero-duration").textContent = formatDuration(meta.duration);
    $("#hero-platform").textContent = (meta.extractor || meta.platform || "WEB").toUpperCase();
    $("#hero-title").textContent = meta.title;
    $("#hero-uploader").textContent = meta.uploader;

    const maxH = meta.heights && meta.heights.length ? meta.heights[0] : null;
    $("#hero-res-badge").textContent = maxH ? `${maxH}p max` : "Video";

    const ccBadge = $("#hero-cc-badge");
    if (meta.has_any_subtitles) {
      ccBadge.textContent = meta.has_manual_subtitles
        ? `${meta.subtitles.length} CC track${meta.subtitles.length > 1 ? "s" : ""}`
        : "Auto CC";
      ccBadge.classList.remove("none");
    } else {
      ccBadge.textContent = "No CC";
      ccBadge.classList.add("none");
    }

    const langSel = $("#sub-lang-select");
    langSel.innerHTML = "";
    if (meta.subtitles && meta.subtitles.length) {
      for (const s of meta.subtitles) {
        const opt = document.createElement("option");
        opt.value = s.code;
        opt.dataset.auto = s.auto ? "1" : "0";
        const baseLabel =
          s.label && s.label.toLowerCase() !== s.code.toLowerCase()
            ? s.label
            : (LANG_NAMES[s.code.toLowerCase()] || s.code.toUpperCase()) + (s.auto ? " (Auto)" : "");
        opt.textContent = `${baseLabel} [${s.code}]`;
        langSel.appendChild(opt);
      }
      const enOpt = Array.from(langSel.options).find((o) => o.value === "en" || o.value.startsWith("en-"));
      if (enOpt) langSel.value = enOpt.value;
    } else {
      const opt = document.createElement("option");
      opt.value = "en";
      opt.textContent = "No subtitles detected";
      langSel.appendChild(opt);
    }

    $$("#quality-group .ms-opt").forEach((pill) => {
      const q = pill.dataset.quality;
      if (["1080", "720", "480"].includes(q) && maxH) {
        pill.classList.toggle("unavailable", Number(q) > maxH);
      } else {
        pill.classList.remove("unavailable");
      }
    });

    setDockState("READY", `Loaded: ${meta.title}`, 0, "");
  } catch (e) {
    setDockState("ERROR", e.message, 0, "", "error");
    toast(e.message, true);
  } finally {
    btn.disabled = false;
    btn.textContent = "Check Link";
  }
}

async function startDownload() {
  const url = $("#url-input").value.trim();
  if (!url) {
    toast("Please paste a video link first.", true);
    return;
  }
  if (state.activeJobId) return;

  const langSel = $("#sub-lang-select");
  const selectedOpt = langSel.options[langSel.selectedIndex];
  const isAutoSub = selectedOpt ? selectedOpt.dataset.auto === "1" : false;

  $("#btn-download").disabled = true;
  $("#btn-cancel").classList.remove("hidden");
  $("#btn-quick-play").classList.add("hidden");
  $("#btn-quick-folder").classList.add("hidden");
  setDockState("STARTING", "Preparing download...", 4, "", "running");

  try {
    const res = await invoke("start_download", {
      payload: {
        url,
        quality: state.quality,
        format: state.format,
        subtitles_enabled: state.subtitlesEnabled,
        subtitle_mode: state.subtitleMode,
        subtitle_lang: langSel.value || "en",
        subtitle_auto: isAutoSub,
        subtitle_style: state.subtitleStyle,
        subtitle_size: state.subtitleSize,
        cookies_browser: $("#cookies-select").value,
        output_dir: $("#output-dir-input").value,
      },
    });
    state.activeJobId = res.job_id;
    pollJob(res.job_id);
  } catch (e) {
    $("#btn-download").disabled = false;
    $("#btn-cancel").classList.add("hidden");
    setDockState("ERROR", e.message, 0, "", "error");
    toast(e.message, true);
  }
}

function pollJob(jobId) {
  if (state.pollTimer) clearInterval(state.pollTimer);
  state.pollTimer = setInterval(async () => {
    try {
      const res = await invoke("get_job", { jobId });
      const job = res.job;
      const telem = [
        job.percent ? `${Math.round(job.percent)}%` : "",
        job.speed || "",
        job.eta || "",
      ]
        .filter(Boolean)
        .join(" · ");

      if (job.status === "completed") {
        clearInterval(state.pollTimer);
        state.pollTimer = null;
        state.activeJobId = null;
        $("#btn-download").disabled = false;
        $("#btn-cancel").classList.add("hidden");

        state.lastCompletedPath = job.result ? job.result.file_path : null;
        if (state.lastCompletedPath) {
          $("#btn-quick-play").classList.remove("hidden");
          $("#btn-quick-folder").classList.remove("hidden");
          if ($("#auto-open-checkbox").checked) {
            openFolder(state.lastCompletedPath);
          }
        }
        setDockState("DONE", job.detail || "Download complete!", 100, "100%", "done");
        toast("Saved: " + (job.result ? job.result.file_name : "Done"));
        const st = await invoke("get_status");
        state.history = st.history || [];
        renderVault();
      } else if (job.status === "error" || job.status === "cancelled") {
        clearInterval(state.pollTimer);
        state.pollTimer = null;
        state.activeJobId = null;
        $("#btn-download").disabled = false;
        $("#btn-cancel").classList.add("hidden");
        setDockState(
          job.status === "cancelled" ? "CANCELLED" : "FAILED",
          job.detail || job.error || "Download stopped",
          0,
          "",
          "error"
        );
        toast(job.detail || "Download stopped", true);
      } else {
        setDockState(job.stage || "WORKING", job.detail || "", job.percent || 5, telem, "running");
      }
    } catch {
      // retry next tick
    }
  }, 600);
}

async function cancelJob() {
  if (!state.activeJobId) return;
  try {
    await invoke("cancel_job", { jobId: state.activeJobId });
    toast("Cancelling...");
  } catch (e) {
    toast(e.message, true);
  }
}

async function browseFolder(targetInputId) {
  try {
    const res = await invoke("browse_folder", { initialDir: $(targetInputId).value || null });
    if (res.path) {
      $("#output-dir-input").value = res.path;
      $("#set-output-dir").value = res.path;
      state.config.output_dir = res.path;
      toast("Folder updated.");
    }
  } catch (e) {
    toast(e.message, true);
  }
}

async function openFolder(path) {
  try {
    await invoke("open_folder", { path: path || $("#output-dir-input").value || null });
  } catch (e) {
    toast(e.message, true);
  }
}

async function openFile(path) {
  try {
    await invoke("open_file", { path });
  } catch (e) {
    toast(e.message, true);
  }
}

function bindEvents() {
  $("#titlebar").addEventListener("mousedown", (e) => {
    if (e.button !== 0 || e.target.closest("button")) return;
    invoke("window_start_drag").catch(() => {});
  });
  $("#btn-win-min").addEventListener("click", () => invoke("window_minimize").catch(() => {}));
  $("#btn-win-close").addEventListener("click", () => invoke("window_close").catch(() => {}));

  $$(".ms-tab").forEach((btn) => {
    btn.addEventListener("click", () => switchView(btn.dataset.view));
  });

  const urlInput = $("#url-input");
  urlInput.addEventListener("input", () => {
    $("#btn-clear").classList.toggle("hidden", !urlInput.value.trim());
  });
  urlInput.addEventListener("keydown", (e) => {
    if (e.key === "Enter") analyzeLink();
  });

  $("#btn-paste").addEventListener("click", async () => {
    try {
      const txt = await navigator.clipboard.readText();
      if (txt) {
        urlInput.value = txt.trim();
        urlInput.dispatchEvent(new Event("input"));
        if (txt.trim().startsWith("http")) analyzeLink();
      }
    } catch {
      urlInput.focus();
      toast("Press Ctrl+V to paste.");
    }
  });

  $("#btn-clear").addEventListener("click", () => {
    urlInput.value = "";
    urlInput.dispatchEvent(new Event("input"));
    state.analyzedMeta = null;
    $("#preview-loaded").classList.add("hidden");
    $("#preview-empty").classList.remove("hidden");
  });

  $("#btn-analyze").addEventListener("click", analyzeLink);
  $("#btn-download").addEventListener("click", startDownload);
  $("#btn-cancel").addEventListener("click", cancelJob);

  $("#btn-quick-play").addEventListener("click", () => openFile(state.lastCompletedPath));
  $("#btn-quick-folder").addEventListener("click", () => openFolder(state.lastCompletedPath));
  $("#btn-open-output-top").addEventListener("click", () => openFolder());
  $("#btn-open-vault-folder").addEventListener("click", () => openFolder());
  $("#btn-browse").addEventListener("click", () => browseFolder("#output-dir-input"));
  $("#btn-set-browse").addEventListener("click", () => browseFolder("#set-output-dir"));

  $$("#quality-group .ms-opt").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.quality = btn.dataset.quality;
      setActivePill("#quality-group", "quality", state.quality);
      if (state.quality !== "audio" && ["mp3", "m4a"].includes(state.format)) {
        state.format = "mp4";
        setActivePill("#format-group", "format", "mp4");
      }
      syncAudioModeUI();
    });
  });

  $$("#format-group .ms-opt").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.format = btn.dataset.format;
      setActivePill("#format-group", "format", state.format);
      if (["mp3", "m4a"].includes(state.format)) {
        state.quality = "audio";
        setActivePill("#quality-group", "quality", "audio");
      } else if (state.quality === "audio") {
        state.quality = "1080";
        setActivePill("#quality-group", "quality", "1080");
      }
      syncAudioModeUI();
    });
  });

  $("#subtitles-checkbox").addEventListener("change", (e) => {
    state.subtitlesEnabled = e.target.checked;
    syncAudioModeUI();
  });

  $$("#sub-mode-group .ms-opt").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.subtitleMode = btn.dataset.submode;
      setActivePill("#sub-mode-group", "submode", state.subtitleMode);
      updateSubtitlePreview();
    });
  });

  $$("#sub-style-group .ms-opt").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.subtitleStyle = btn.dataset.substyle;
      setActivePill("#sub-style-group", "substyle", state.subtitleStyle);
      updateSubtitlePreview();
    });
  });

  $$("#sub-size-group .ms-opt").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.subtitleSize = btn.dataset.subsize;
      setActivePill("#sub-size-group", "subsize", state.subtitleSize);
      updateSubtitlePreview();
    });
  });

  $("#btn-save-settings").addEventListener("click", async () => {
    try {
      await invoke("save_settings", {
        payload: {
          output_dir: $("#set-output-dir").value,
          default_quality: $("#set-default-quality").value,
          default_subtitle_mode: $("#set-default-submode").value,
          default_subtitles_enabled: state.subtitlesEnabled,
          default_subtitle_style: state.subtitleStyle,
          default_subtitle_size: state.subtitleSize,
          default_cookies_browser: $("#cookies-select").value,
        },
      });
      toast("Defaults saved.");
    } catch (e) {
      toast(e.message, true);
    }
  });

  $("#btn-update-ytdlp").addEventListener("click", async () => {
    const btn = $("#btn-update-ytdlp");
    btn.disabled = true;
    btn.textContent = "Updating...";
    try {
      const res = await invoke("update_ytdlp");
      toast(res.message || "yt-dlp updated.");
    } catch (e) {
      toast(e.message, true);
    } finally {
      btn.disabled = false;
      btn.textContent = "Update yt-dlp";
    }
  });
}

bindEvents();
loadStatus();
