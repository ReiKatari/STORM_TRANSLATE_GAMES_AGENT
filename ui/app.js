(function () {
  const THEMES = [
    ["midnight", "MIDNIGHT"], ["night", "NIGHT"], ["dark", "DARK"], ["day", "DAY"],
    ["fantasy", "FANTASY"], ["cyberpunk", "CYBERPUNK"], ["warhammer", "WARHAMMER 40K"],
    ["elemental", "ELEMENTAL"], ["storm", "STORM"],
  ];
  const ACCENTS = [
    "#8B5CF6", "#06B6D4", "#3B82F6", "#6366F1", "#14B8A6", "#10B981",
    "#84CC16", "#F59E0B", "#F97316", "#EF4444", "#F43F5E", "#EC4899", "#E2E8F0",
  ];
  const QUICK_LEVELS = ["Q4", "Q5", "Q6", "Q7", "Q8", "Q9", "Q10", "Q11", "Q12", "Q13", "Q14", "Q15", "Q16", "Q17", "Q18"];
  const FONTS = [
    ["Century Gothic", "Century Gothic", '"Century Gothic", "Trebuchet MS", sans-serif'],
    ["Inter", "Inter Variable", '"Inter", "Segoe UI", system-ui, sans-serif'],
    ["Plus Jakarta Sans", "Plus Jakarta Sans", '"Plus Jakarta Sans", "Bahnschrift", "Segoe UI", sans-serif'],
    ["Geist", "Geist Sans", '"Geist", "Calibri", "Segoe UI", sans-serif'],
    ["Manrope", "Manrope", '"Manrope", "Corbel", "Segoe UI", sans-serif'],
    ["Outfit", "Outfit", '"Outfit", "Candara", "Segoe UI", sans-serif'],
    ["Montserrat", "Montserrat", '"Montserrat", "Trebuchet MS", "Segoe UI", sans-serif'],
    ["Rubik", "Rubik", '"Rubik", "Verdana", "Segoe UI", sans-serif'],
    ["Rajdhani", "Rajdhani", '"Rajdhani", "Franklin Gothic Medium", "Segoe UI", sans-serif'],
    ["JetBrains Mono", "JetBrains Mono", '"JetBrains Mono", "Consolas", monospace'],
    ["Cascadia Code", "Cascadia Code", '"Cascadia Code", "Cascadia Mono", "Courier New", monospace'],
  ];
  const THEME_PREV = {
    midnight: ["#0d0b18", "#141026", "#f8fafc", "#b5a9d8"],
    night: ["#040508", "#0a0d14", "#eef2fa", "#9aa7c2"],
    dark: ["#111318", "#191c22", "#f4f4f6", "#a1a7b3"],
    day: ["#f4f6fb", "#e9eef7", "#0f172a", "#334155"],
    fantasy: ["#0e1324", "#1a1530", "#fef9c3", "#cbb8de"],
    cyberpunk: ["#0b0a10", "#151026", "#f8fafc", "#7dd3fc"],
    warhammer: ["#0c0a08", "#191410", "#fef3c7", "#bda98c"],
    elemental: ["#091318", "#102028", "#effafd", "#8fc1cf"],
    storm: ["#070b1a", "#101936", "#f1f5ff", "#9eb4e4"],
  };
  let guideChapterIdx = 0;
  let guidePinIdx = 0;
  let mobileDrawerOpen = false;
  let isWindowMaximized = false;
  let activeUpdateInfo = null;
  let selectedUpdateMirror = "storm";
  const PAGE_SIZE = 80;

  let appState = null;
  let lastSessionId = null;
  let lastSessionRunning = false;
  let lastStudioId = null;
  let activeTab = "overview";
  let showOverlay = true;
  let shotsTabFilter = "all";
  let issueOriginFilter = "all";
  let issueSearchText = "";
  let libSearchText = "";
  let lbShotId = null;
  let lbMode = "annotated";
  let lbDrawEnabled = false;
  let drawStart = null;
  let drawBox = null;
  let pendingAnnotation = null;

  // Studio UI state
  let stTextFilter = "all";
  let stTextSearch = "";
  let stTextPage = 0;
  let stGroupDupes = true;
  let stExpandedGroups = new Set();
  let stSelectedMediaId = null;
  let reHexOffset = 0;
  let reHexArch = "auto";
  let reHexEnc = "ascii";
  let reLastHex = null;
  let reVfSearch = "";
  let texEdId = null;
  let texEdTool = "brush";
  let texEdDrawing = false;
  let texEdZoom = 3;
  let texEdUndoStack = [];
  let texEdRedoStack = [];
  let texEdShapeStart = null;
  let texEdShapeSnap = null;
  let texEdGridSize = 0;
  let trScope = "untranslated";
  let stLastDisplaySliceIds = [];
  let stFileFilter = "";
  let stFocusedRowId = null;
  let stTmSuggestions = new Map();
  let vwfRowId = null;
  let vwfPageIdx = 0;
  let lastDiffReport = null;

  /* ===== CUSTOM CENTERED MODAL DROPDOWN (Laws 50, 55, 61) ===== */
  let activeDd = null;
  let ddPortalEl = null;
  let ddKbIdx = -1;

  function closeActiveDropdown() {
    if (activeDd && activeDd.wrap) activeDd.wrap.classList.remove("open");
    activeDd = null;
    if (ddPortalEl) {
      ddPortalEl.remove();
      ddPortalEl = null;
    }
    ddKbIdx = -1;
  }

  function getSelectFieldInfo(sel) {
    const row = sel.closest(".form-row");
    const lblEl = row ? row.querySelector(".form-label") : null;
    const svg = lblEl ? lblEl.querySelector("svg") : null;
    const title = (lblEl && lblEl.textContent.trim()) || sel.getAttribute("title") || sel.getAttribute("aria-label") || "";
    return { icoHtml: svg ? svg.outerHTML : "", title };
  }

  function openDropdownFor(sel, wrap, trigger) {
    if (activeDd && activeDd.sel === sel) {
      closeActiveDropdown();
      return;
    }
    closeActiveDropdown();
    const { icoHtml, title } = getSelectFieldInfo(sel);
    const opts = Array.from(sel.options || []);
    const portal = document.createElement("div");
    portal.className = "ss-portal";
    const menu = document.createElement("div");
    menu.className = "ss-menu";
    menu.setAttribute("role", "listbox");
    if (title) {
      const head = document.createElement("div");
      head.className = "ss-head";
      head.innerHTML = `<span class="ss-head-title">${icoHtml}<span>${esc(title)}</span></span>`;
      menu.appendChild(head);
    }
    const list = document.createElement("div");
    list.className = "ss-list";
    list.innerHTML = opts.map((opt, idx) =>
      `<button class="ss-item ${opt.value === sel.value ? "active" : ""}" data-dd-idx="${idx}" type="button" role="option"><span class="ss-mark"></span><span class="ss-label">${esc(opt.textContent || opt.label || opt.value)}</span></button>`
    ).join("");
    menu.appendChild(list);
    let downOnBackdrop = false;
    portal.addEventListener("pointerdown", (e) => { downOnBackdrop = e.target === portal; });
    portal.addEventListener("click", (e) => { if (e.target === portal && downOnBackdrop) closeActiveDropdown(); });
    portal.appendChild(menu);
    document.body.appendChild(portal);
    ddPortalEl = portal;
    wrap.classList.add("open");
    activeDd = { sel, wrap, trigger };
    ddKbIdx = Math.max(0, opts.findIndex((o) => o.value === sel.value));
    list.querySelectorAll(".ss-item").forEach((btn) => {
      btn.onclick = (ev) => {
        ev.stopPropagation();
        const opt = opts[Number(btn.dataset.ddIdx)];
        if (opt && sel.value !== opt.value) {
          sel.value = opt.value;
          syncStormSelect(sel);
          sel.dispatchEvent(new Event("change", { bubbles: true }));
        }
        closeActiveDropdown();
      };
    });
    const act = list.querySelector(".ss-item.active");
    if (act) act.scrollIntoView({ block: "nearest" });
  }

  function syncStormSelect(sel) {
    if (!sel) return;
    let wrap = sel.__stormDdWrap;
    if (!wrap || !wrap.isConnected) {
      enhanceStormSelect(sel);
      wrap = sel.__stormDdWrap;
    }
    if (!wrap) return;
    const { icoHtml } = getSelectFieldInfo(sel);
    const leftEl = wrap.querySelector(".storm-dd-left");
    const chosen = sel.options[sel.selectedIndex] || sel.options[0];
    const lbl = chosen ? (chosen.textContent || chosen.value) : "-";
    if (leftEl) leftEl.innerHTML = `${icoHtml}<span class="storm-dd-value">${esc(lbl)}</span>`;
  }

  function enhanceStormSelect(sel) {
    if (!sel || sel.dataset.ddEnhanced === "1") {
      syncStormSelect(sel);
      return;
    }
    sel.dataset.ddEnhanced = "1";
    const isCompact = sel.classList.contains("st-enc-select");
    const isSm = sel.style.height === "30px" || sel.id === "stBranchSelect" || sel.id === "reHexArchSel" || sel.id === "reHexEncSel";
    const isFull = !!sel.closest(".form-row");
    const wrap = document.createElement("div");
    wrap.className = `storm-dd${isCompact ? " dd-compact" : isSm ? " dd-sm" : ""}${isFull ? " full" : ""}`;
    const trigger = document.createElement("button");
    trigger.type = "button";
    trigger.className = "storm-dd-trigger";
    trigger.innerHTML = `<span class="storm-dd-left"><span class="storm-dd-value"></span></span><svg class="storm-dd-chevron" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 6l4 4 4-4"/></svg>`;
    sel.parentNode.insertBefore(wrap, sel);
    wrap.appendChild(sel);
    wrap.appendChild(trigger);
    sel.classList.add("storm-select-native");
    sel.__stormDdWrap = wrap;
    trigger.onclick = (e) => { e.preventDefault(); e.stopPropagation(); openDropdownFor(sel, wrap, trigger); };
    trigger.onkeydown = (e) => {
      if (e.key === "ArrowDown" || e.key === "ArrowUp" || e.key === "Enter" || e.key === " ") {
        if (!activeDd || activeDd.sel !== sel) {
          e.preventDefault();
          openDropdownFor(sel, wrap, trigger);
          return;
        }
        const items = ddPortalEl ? Array.from(ddPortalEl.querySelectorAll(".ss-item")) : [];
        if (!items.length) return;
        if (e.key === "ArrowDown") { e.preventDefault(); ddKbIdx = (ddKbIdx + 1) % items.length; }
        else if (e.key === "ArrowUp") { e.preventDefault(); ddKbIdx = (ddKbIdx - 1 + items.length) % items.length; }
        else if (e.key === "Enter" && ddKbIdx >= 0) { e.preventDefault(); items[ddKbIdx].click(); return; }
        items.forEach((it, i) => it.classList.toggle("kb-active", i === ddKbIdx));
        if (items[ddKbIdx]) items[ddKbIdx].scrollIntoView({ block: "nearest" });
      }
    };
    syncStormSelect(sel);
  }

  function syncAllStormSelects() {
    document.querySelectorAll("select.storm-select").forEach(enhanceStormSelect);
  }

  function syncRangeFill(el) {
    if (!el) return;
    const min = Number(el.min || 0);
    const max = Number(el.max || 100);
    const val = Number(el.value || 0);
    const pct = max > min ? Math.max(0, Math.min(100, ((val - min) / (max - min)) * 100)) : 0;
    el.style.setProperty("--range-pct", `${pct.toFixed(1)}%`);
  }

  function formatRegionalDate(raw) {
    if (!raw) return "";
    const normalized = String(raw).trim().replace(" ", "T");
    const d = new Date(normalized);
    if (isNaN(d.getTime())) return String(raw);
    const lang = effectiveLang();
    if (["ru", "be", "uk", "de"].includes(lang)) {
      const p2 = (n) => String(n).padStart(2, "0");
      return `${p2(d.getDate())}.${p2(d.getMonth() + 1)}.${d.getFullYear()} ${p2(d.getHours())}:${p2(d.getMinutes())}`;
    }
    try {
      return new Intl.DateTimeFormat(lang, {
        day: "2-digit", month: "2-digit", year: "numeric", hour: "2-digit", minute: "2-digit",
      }).format(d);
    } catch {
      return d.toLocaleString();
    }
  }

  function formatBytes(sz) {
    const n = Number(sz || 0);
    if (n <= 0) return "";
    if (n >= 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(2)} MB`;
    return `${Math.max(1, Math.round(n / 1024))} KB`;
  }

  function syncWindowMaxIcon() {
    const btn = document.getElementById("btnWinMax");
    const svg = document.getElementById("winMaxSvg");
    if (btn) btn.title = tr(isWindowMaximized ? "tip_restore" : "tip_max");
    if (svg) {
      svg.innerHTML = isWindowMaximized
        ? '<rect x="3" y="5" width="7.5" height="7.5" rx="1.2"/><path d="M5.5 5V3.8A1.2 1.2 0 0 1 6.7 2.6h5.5a1.2 1.2 0 0 1 1.2 1.2v5.5a1.2 1.2 0 0 1-1.2 1.2H10.5"/>'
        : '<rect x="3.5" y="3.5" width="9" height="9" rx="1.5"/>';
    }
  }

  function sendIpc(cmd, payload) {
    try { window.ipc.postMessage(JSON.stringify({ cmd, payload: payload || {} })); }
    catch (e) { console.error("IPC", e); }
  }

  function esc(s) {
    return String(s == null ? "" : s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function renderOrigWithCtrlTokens(raw) {
    const safe = esc(raw);
    const tip = esc(tr("st_ctrl_tok_tip"));
    return safe.replace(
      /(%\d*\$?[sdifuxXoc]|\{[A-Za-z0-9_]+\}|\[[A-Z0-9_:/=\-]*[A-Z0-9][A-Z0-9_:/=\-]*\]|&lt;\/?[A-Za-z0-9_]+&gt;)/g,
      `<span class="st-ctrl-tok" title="${tip}">$1</span>`
    );
  }

  function hexToRgbTuple(hex) {
    const c = (hex || "#8B5CF6").replace("#", "");
    if (c.length !== 6) return [139, 92, 246];
    const r = parseInt(c.slice(0, 2), 16);
    const g = parseInt(c.slice(2, 4), 16);
    const b = parseInt(c.slice(4, 6), 16);
    if (Number.isNaN(r) || Number.isNaN(g) || Number.isNaN(b)) return [139, 92, 246];
    return [r, g, b];
  }

  function hexToRgb(hex) {
    const [r, g, b] = hexToRgbTuple(hex);
    return `${r}, ${g}, ${b}`;
  }

  const ACCENT_BTN_GRADIENTS = {
    "#8b5cf6": ["#7c3aed", "#6d28d9"],
    "#06b6d4": ["#0e7490", "#155e75"],
    "#3b82f6": ["#2563eb", "#1d4ed8"],
    "#6366f1": ["#4f46e5", "#4338ca"],
    "#14b8a6": ["#0f766e", "#115e59"],
    "#10b981": ["#047857", "#065f46"],
    "#84cc16": ["#4d7c0f", "#3f6212"],
    "#f59e0b": ["#b45309", "#92400e"],
    "#f97316": ["#c2410c", "#9a3412"],
    "#ef4444": ["#dc2626", "#b91c1c"],
    "#f43f5e": ["#e11d48", "#be123c"],
    "#ec4899": ["#db2777", "#be185d"],
    "#e2e8f0": ["#475569", "#334155"],
  };

  function accentBtnGradFor(hex) {
    const k = String(hex || "#8b5cf6").trim().toLowerCase();
    return ACCENT_BTN_GRADIENTS[k] || ["#7c3aed", "#6d28d9"];
  }

  function accentFgFor(_hex) {
    // STORM HYPER VELVET 2.0.0: uniform crisp #ffffff text on harmonized jewel gradients (WCAG AA >= 4.5:1)
    return "#ffffff";
  }

  function detectOsLangFromState() {
    const osLang = (appState && appState.os_language) || (navigator.language || "en");
    const norm = String(osLang).toLowerCase();
    if (norm.startsWith("pt")) return "pt-BR";
    if (norm.startsWith("zh")) return "zh";
    const two = norm.slice(0, 2);
    if (window.STORM_I18N && window.STORM_I18N[two]) return two;
    return "en";
  }

  function effectiveLang() {
    const raw = (appState && appState.settings && appState.settings.language) || "auto";
    if (raw === "auto") return detectOsLangFromState();
    return (window.STORM_I18N && window.STORM_I18N[raw]) ? raw : "en";
  }

  function tr(key) {
    const lang = effectiveLang();
    const dict = (window.STORM_I18N && window.STORM_I18N[lang]) || (window.STORM_I18N && window.STORM_I18N.en) || {};
    return dict[key] || (window.STORM_I18N && window.STORM_I18N.en && window.STORM_I18N.en[key]) || key;
  }

  function populateLanguageSelect() {
    const sel = document.getElementById("setLang");
    if (!sel) return;
    const langs = window.STORM_LANGS || [];
    const autoBase = tr("lang_auto_os");
    const osCode = detectOsLangFromState();
    const osPack = langs.find((lp) => lp.code === osCode);
    const autoLabel = osPack ? `${autoBase} - ${osPack.endonym}` : autoBase;
    const opts = [`<option value="auto">${esc(autoLabel)}</option>`].concat(
      langs.map((lp) => `<option value="${esc(lp.code)}">${esc(lp.endonym)}</option>`)
    );
    sel.innerHTML = opts.join("");
  }

  function fontStackFor(id) {
    const found = FONTS.find((f) => f[0] === id);
    return found ? found[2] : FONTS[0][2];
  }

  function applyThemeAndI18n(settings) {
    if (!settings) return;
    const lang = effectiveLang();
    const meta = (window.STORM_LANGS || []).find((l) => l.code === lang);
    document.documentElement.lang = lang;
    document.documentElement.dir = (meta && meta.rtl) ? "rtl" : "ltr";

    document.body.className = `theme-${settings.theme || "midnight"}${settings.sidebar_collapsed ? " sidebar-collapsed" : ""}`;
    const accent = settings.accent || "#8B5CF6";
    const [btnTop, btnBot] = accentBtnGradFor(accent);
    document.documentElement.style.setProperty("--accent", accent);
    document.documentElement.style.setProperty("--accent-rgb", hexToRgb(accent));
    document.documentElement.style.setProperty("--accent-fg", "#ffffff");
    document.documentElement.style.setProperty("--s-btn-top", btnTop);
    document.documentElement.style.setProperty("--s-btn-bot", btnBot);
    document.documentElement.style.setProperty("--font-family", fontStackFor(settings.font || "Century Gothic"));
    const scale = settings.scale === "auto" ? 1 : Number(settings.scale || 100) / 100;
    document.documentElement.style.setProperty("--ui-scale", String(scale));

    document.querySelectorAll("[data-i18n]").forEach((el) => {
      const k = el.getAttribute("data-i18n");
      if (k) el.textContent = tr(k);
    });
    document.querySelectorAll("[data-i18n-placeholder]").forEach((el) => {
      const k = el.getAttribute("data-i18n-placeholder");
      if (k) el.setAttribute("placeholder", tr(k));
    });
    document.querySelectorAll("[data-i18n-title]").forEach((el) => {
      const k = el.getAttribute("data-i18n-title");
      if (k) el.setAttribute("title", tr(k));
    });
    populateLanguageSelect();
    const langSel = document.getElementById("setLang");
    if (langSel) langSel.value = settings.language || "auto";
    const sbBtn = document.getElementById("btnToggleSidebar");
    if (sbBtn) sbBtn.classList.toggle("active", !!settings.sidebar_collapsed);
    const ovBtn = document.getElementById("btnToggleAnnotPreview");
    if (ovBtn) ovBtn.textContent = showOverlay ? tr("toggle_overlay") : tr("toggle_overlay_off");
    syncWindowMaxIcon();
    updateShotsHeading(appState ? appState.active_session : null);
    if (activeTab === "guide") renderGuideView();
  }

  function switchTab(tab) {
    activeTab = tab;
    document.querySelectorAll(".nav-pill[data-tab]").forEach((b) => {
      b.classList.toggle("active", b.dataset.tab === tab);
    });
    document.querySelectorAll(".tab-view").forEach((v) => v.classList.remove("active"));
    const el = document.getElementById("tab" + tab.charAt(0).toUpperCase() + tab.slice(1));
    if (el) el.classList.add("active");
    if (mobileDrawerOpen) setMobileDrawer(false);
    if (tab === "guide") {
      renderGuideView();
    } else if (appState) {
      const sess = appState.active_session;
      const sp = appState.studio_project;
      if (sess) {
        if (tab === "overview") renderOverviewSummary(sess);
        else if (tab === "screenshots") renderScreenshots(sess);
        else if (tab === "issues") renderIssues(sess);
        else if (tab === "gates") renderGates(sess);
        else if (tab === "console") renderConsole(sess);
      }
      if (sp) {
        if (tab === "studioTexts") { renderStudioTexts(sp); requestAnimationFrame(autoSizeAllStudioTextareas); }
        else if (tab === "studioTextures") renderStudioTextures(sp);
        else if (tab === "studioMedia") renderStudioMedia(sp);
        else if (tab === "studioRe") { renderStudioRe(sp); if (sp.re_report) requestReHex(reHexOffset); }
        else if (tab === "studioProtections") renderStudioProtections(sp);
        else if (tab === "studioBugs") renderStudioBugs(sp);
        else if (tab === "studioBranches") renderStudioBranches(sp);
      }
      if (tab === "library") renderLibrary();
    }
  }

  function applyModeUI(mode) {
    const isStudio = mode === "studio";
    document.getElementById("modeBtnQa").classList.toggle("active", !isStudio);
    document.getElementById("modeBtnStudio").classList.toggle("active", isStudio);
    document.getElementById("navGroupQa").classList.toggle("hidden", isStudio);
    document.getElementById("navGroupStudio").classList.toggle("hidden", !isStudio);
    if (isStudio && !activeTab.startsWith("studio") && activeTab !== "library") {
      switchTab("studioTexts");
    } else if (!isStudio && activeTab.startsWith("studio")) {
      switchTab("overview");
    }
  }

  let lastModalOpener = null;
  function openModal(id) {
    const el = document.getElementById(id);
    if (!el) return;
    lastModalOpener = document.activeElement;
    el.setAttribute("role", "dialog");
    el.setAttribute("aria-modal", "true");
    el.classList.remove("hidden");
    const first = el.querySelector("button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex='0']");
    if (first && typeof first.focus === "function") setTimeout(() => first.focus(), 10);
  }
  function closeModal(id) {
    const el = document.getElementById(id);
    if (el) el.classList.add("hidden");
    if (lastModalOpener && typeof lastModalOpener.focus === "function" && lastModalOpener.isConnected) {
      lastModalOpener.focus();
      lastModalOpener = null;
    }
  }
  function showToast(kind, text) {
    const stack = document.getElementById("toastStack");
    if (!stack) return;
    const t = document.createElement("div");
    t.className = `toast toast-${kind || "info"}`;
    t.textContent = text;
    stack.appendChild(t);
    setTimeout(() => t.remove(), 4500);
  }

  function updateSettingsField(patch) {
    if (!appState || !appState.settings) return;
    const next = Object.assign({}, appState.settings, patch);
    appState.settings = next;
    applyThemeAndI18n(next);
    sendIpc("update_settings", next);
  }

  function applyAppearancePreview(ovr) {
    const pv = document.getElementById("appearancePreview");
    const badge = document.getElementById("previewStateBadge");
    const fs = document.getElementById("previewFontSample");
    if (!pv || !appState || !appState.settings) return;
    const s = appState.settings;
    const th = (ovr && ovr.theme) || s.theme || "midnight";
    const ac = (ovr && ovr.accent) || s.accent || "#8B5CF6";
    const fn = (ovr && ovr.font) || s.font || "Century Gothic";
    const pal = THEME_PREV[th] || THEME_PREV.midnight;
    const themeMeta = THEMES.find((t) => t[0] === th);
    pv.setAttribute("data-preview-theme", th);
    pv.style.setProperty("--prev-bg", pal[0]);
    pv.style.setProperty("--prev-bg-2", pal[1]);
    pv.style.setProperty("--prev-text", pal[2]);
    pv.style.setProperty("--prev-muted", pal[3]);
    pv.style.setProperty("--prev-accent", ac);
    pv.style.setProperty("--prev-accent-rgb", hexToRgb(ac));
    pv.style.setProperty("--prev-accent-fg", accentFgFor(ac));
    pv.style.setProperty("--prev-font", fontStackFor(fn));
    if (fs) fs.textContent = fn;
    if (badge) badge.textContent = `${themeMeta ? themeMeta[1] : th.toUpperCase()} - ${ac.toUpperCase()} - ${fn}`;
  }

  function renderSidebarStatusCard() {
    const card = document.getElementById("sidebarStatusCard");
    if (!card || !appState) return;
    const s = appState.settings || {};
    const rs = appState.rules_stats || {};
    const modeLbl = appState.is_portable ? tr("sys_mode_port") : tr("sys_mode_inst");
    card.innerHTML = `
      <div class="sidebar-status-row"><span class="sidebar-status-lbl hv-field-label">${esc(tr("sb_stat_target"))}</span><span class="sidebar-status-val tabular">${esc(s.target_level || "Q18")}</span></div>
      <div class="sidebar-status-row"><span class="sidebar-status-lbl hv-field-label">${esc(tr("sb_stat_std"))}</span><span class="sidebar-status-val tabular">${esc(rs.rules_count || 3560)} / ${esc(rs.gates_count || 56)}G</span></div>
      <div class="sidebar-status-row"><span class="sidebar-status-lbl hv-field-label">${esc(tr("sb_stat_mode"))}</span><span class="sidebar-status-val">${esc(modeLbl)}</span></div>`;
  }

  function renderAboutTab() {
    if (!appState) return;
    const ver = appState.version || "2.8.0";
    const av = document.getElementById("aboutVersion");
    if (av) av.textContent = ver;
    const modeLabel = appState.is_portable ? tr("sys_mode_port") : tr("sys_mode_inst");
    const rs = appState.rules_stats || {};
    const sysCard = document.getElementById("aboutSysCard");
    if (sysCard) {
      document.getElementById("aboutSysCard").innerHTML = `
        <div class="about-sys-tile hv-facet-field"><span class="hv-field-label">${esc(tr("sys_version"))}</span><strong class="tabular">${esc(ver)}</strong></div>
        <div class="about-sys-tile hv-facet-field"><span class="hv-field-label">${esc(tr("sys_os"))}</span><strong>Windows x64</strong></div>
        <div class="about-sys-tile hv-facet-field"><span class="hv-field-label">${esc(tr("sys_engine"))}</span><strong>Rust + WebView2</strong></div>
        <div class="about-sys-tile hv-facet-field"><span class="hv-field-label">${esc(tr("sys_mode"))}</span><strong>${esc(modeLabel)}</strong></div>
        <div class="about-sys-tile hv-facet-field"><span class="hv-field-label">${esc(tr("sys_sec"))}</span><strong>DPAPI + Authenticode</strong></div>
        <div class="about-sys-tile hv-facet-field"><span class="hv-field-label">${esc(tr("sys_rules"))}</span><strong class="tabular">${esc(rs.rules_count || 3560)} / ${esc(rs.gates_count || 56)}G / Q18</strong></div>`;
    }
  }

  function renderSettingsPickers() {
    const s = (appState && appState.settings) || {};
    const tc = document.getElementById("themeChips");
    tc.innerHTML = THEMES.map(([id, lbl]) => {
      const sw = (THEME_PREV[id] || THEME_PREV.midnight)[0];
      return `<button class="theme-chip ${s.theme === id ? "active" : ""}" data-theme="${id}" type="button"><span class="theme-swatch" style="background:${sw}"></span>${lbl}</button>`;
    }).join("");
    tc.querySelectorAll(".theme-chip").forEach((b) => {
      b.onpointerenter = b.onfocus = () => applyAppearancePreview({ theme: b.dataset.theme });
      b.onpointerleave = b.onblur = () => applyAppearancePreview(null);
      b.onclick = () => { updateSettingsField({ theme: b.dataset.theme }); renderSettingsPickers(); };
    });
    const ad = document.getElementById("accentDots");
    ad.innerHTML = ACCENTS.map((hex) =>
      `<button class="accent-dot ${(s.accent || "").toUpperCase() === hex ? "active" : ""}" style="background:${hex}" data-accent="${hex}" type="button"></button>`
    ).join("");
    ad.querySelectorAll(".accent-dot").forEach((b) => {
      b.onpointerenter = b.onfocus = () => applyAppearancePreview({ accent: b.dataset.accent });
      b.onpointerleave = b.onblur = () => applyAppearancePreview(null);
      b.onclick = () => { updateSettingsField({ accent: b.dataset.accent }); renderSettingsPickers(); };
    });
    const fp = document.getElementById("fontPills");
    if (fp) {
      fp.innerHTML = FONTS.map(([id, lbl, stack]) =>
        `<button class="font-pill ${(s.font || "Century Gothic") === id ? "active" : ""}" data-font="${esc(id)}" style="font-family:${esc(stack)}" type="button">${esc(lbl)}</button>`
      ).join("");
      fp.querySelectorAll(".font-pill").forEach((b) => {
        b.onpointerenter = b.onfocus = () => applyAppearancePreview({ font: b.dataset.font });
        b.onpointerleave = b.onblur = () => applyAppearancePreview(null);
        b.onclick = () => { updateSettingsField({ font: b.dataset.font }); renderSettingsPickers(); };
      });
    }
    populateLanguageSelect();
    [["setLang", s.language || "auto"], ["setScale", s.scale], ["setTargetLevel", s.target_level || "Q18"],
     ["setToolsDir", s.tools_dir], ["setTranslateRoot", s.translate_root], ["setPythonExe", s.python_exe], ["setAgyExe", s.agy_exe],
     ["setTrProvider", s.translator_provider || "auto"], ["setTrModel", s.translator_model || ""],
     ["setTrApiKey", s.translator_api_key || ""], ["setTrEndpoint", s.translator_endpoint || ""],
     ["setTrSrcLang", s.translator_source_lang || "auto"], ["setTrTgtLang", s.translator_target_lang || "ru"],
     ["setTrCustomPrompt", s.translator_custom_prompt || ""]]
      .forEach(([id, val]) => {
        const el = document.getElementById(id);
        if (el && val != null && document.activeElement !== el) el.value = val;
      });
    const dpapiBadge = document.getElementById("dpapiKeyBadge");
    if (dpapiBadge) dpapiBadge.classList.toggle("hidden", !(appState && appState.has_api_key));
    const dataLine = document.getElementById("sysDataDirLine");
    if (dataLine && appState && appState.data_dir) dataLine.textContent = appState.data_dir;
    const ctEl = document.getElementById("setCloseToTray");
    if (ctEl) ctEl.checked = s.close_to_tray !== false;
    const auEl = document.getElementById("setAutoUpdates");
    if (auEl) auEl.checked = s.auto_check_updates !== false;
    document.getElementById("setAlwaysOnTop").checked = !!s.always_on_top;
    const ecoEl = document.getElementById("setSyncEco");
    if (ecoEl) ecoEl.checked = s.sync_ecosystem_profile !== false;
    const gEl = document.getElementById("setTrGlossary");
    if (gEl) gEl.checked = s.translator_use_glossary !== false;
    const bEl = document.getElementById("setTrBytes");
    if (bEl) bEl.checked = s.translator_respect_bytes !== false;
    const tmEl = document.getElementById("setTrUseTm");
    if (tmEl) tmEl.checked = s.translator_use_tm !== false;
    const mc = document.getElementById("settingsModalCard");
    if (mc && s.settings_modal_w && s.settings_modal_h) {
      mc.style.width = `${Math.max(680, s.settings_modal_w)}px`;
      mc.style.height = `${Math.max(480, s.settings_modal_h)}px`;
    }
    applyAppearancePreview(null);
    renderAboutTab();
    syncAllStormSelects();
  }

  function renderLevelPills() {
    const wrap = document.getElementById("targetLevelPills");
    const cur = (appState && appState.settings && appState.settings.target_level) || "Q18";
    wrap.innerHTML = QUICK_LEVELS.map((lvl) =>
      `<button class="lvl-pill ${lvl === cur ? "active" : ""}" data-lvl="${lvl}" type="button">${lvl}</button>`
    ).join("");
    wrap.querySelectorAll(".lvl-pill").forEach((b) => {
      b.onclick = () => { updateSettingsField({ target_level: b.dataset.lvl }); renderLevelPills(); };
    });
    document.getElementById("chkAllFiles").checked = !!(appState && appState.settings.all_files);
    document.getElementById("chkBeyondRules").checked = !!(appState && appState.settings.run_beyond_rules);
    document.getElementById("chkPyVisual").checked = !!(appState && appState.settings.run_spec_free_python_visual);
  }

  function getHonestLevelInfo(sess) {
    const gates = (sess && sess.gates) || [];
    const passCnt = gates.length
      ? gates.filter((g) => String(g.status || "").toUpperCase() === "PASS").length
      : (sess ? (sess.summary_gates_pass || 0) : 0);
    const failCnt = gates.length
      ? gates.filter((g) => {
          const s = String(g.status || "").toUpperCase();
          return s === "FAIL" || s === "CONFIG_MISSING" || s === "INTERNAL_ERROR";
        }).length
      : (sess ? (sess.summary_gates_fail || 0) : 0);
    const pendingCnt = gates.filter((g) => {
      const s = String(g.status || "").toUpperCase();
      return s === "PENDING" || s === "RUNNING" || s === "IN_PROGRESS";
    }).length;
    const naCnt = gates.length
      ? gates.filter((g) => {
          const s = String(g.status || "").toUpperCase();
          return s === "N/A" || s === "NA" || s === "SKIPPED";
        }).length
      : (sess ? (sess.summary_gates_na || 0) : 0);

    if (passCnt === 0 && failCnt === 0) {
      return {
        label: tr("level_rom_eval"),
        cls: "lvl-muted",
        colCls: "col-muted",
        passCnt,
        failCnt,
        pendingCnt,
        naCnt,
      };
    }
    const lvl = String((sess && sess.achieved_level) || "Q0").toUpperCase();
    const m = lvl.match(/^Q(\d+)/);
    const num = m ? parseInt(m[1], 10) : 0;
    let cls = "lvl-rose";
    let colCls = "col-rose";
    if (num >= 4) { cls = "lvl-emerald"; colCls = "col-emerald"; }
    else if (num >= 2) { cls = "lvl-cyan"; colCls = "col-cyan"; }
    else if (num >= 1) { cls = "lvl-amber"; colCls = "col-amber"; }
    return { label: lvl, cls, colCls, passCnt, failCnt, pendingCnt, naCnt };
  }

  function gateStatusText(status) {
    const s = String(status || "SKIPPED").toUpperCase();
    if (s === "PASS") return tr("gate_passed");
    if (s === "FAIL" || s === "CONFIG_MISSING" || s === "INTERNAL_ERROR") return tr("gate_failed");
    if (s === "PENDING" || s === "RUNNING" || s === "IN_PROGRESS") return tr("gate_pending");
    return tr("gate_na");
  }

  function updateShotsHeading(sess) {
    const hd = document.getElementById("shotsTabHeading");
    if (!hd) return;
    if (!sess) {
      hd.textContent = tr("shots_title_all");
      return;
    }
    const all = sess.screenshots || [];
    const faulty = all.filter((s) => (s.error_count + s.warning_count + s.suspected_count) > 0);
    if (shotsTabFilter === "faulty") {
      hd.textContent = `${tr("shots_title_faulty")} (${faulty.length})`;
    } else {
      hd.textContent = `${tr("shots_title_all")} (${all.length})`;
    }
  }

  function renderState() {
    if (!appState) return;
    applyThemeAndI18n(appState.settings);
    applyModeUI(appState.settings.app_mode || "qa");

    const sess = appState.active_session;
    const sp = appState.studio_project;
    const isStudio = (appState.settings.app_mode || "qa") === "studio";

    const curSessId = sess ? (sess.session_id || null) : null;
    const curSessRunning = !!(sess && sess.is_running);
    if (sess && ((curSessId && curSessId !== lastSessionId) || (curSessRunning && !lastSessionRunning))) {
      const lbEl = document.getElementById("lightboxModal");
      if (lbEl && !lbEl.classList.contains("hidden")) {
        closeModal("lightboxModal");
      }
      lbShotId = null;
      if (!isStudio && activeTab !== "overview") {
        switchTab("overview");
      }
    }
    lastSessionId = curSessId;
    lastSessionRunning = curSessRunning;

    const curStudioId = sp ? (sp.project_id || sp.source_path || null) : null;
    if (sp && curStudioId && curStudioId !== lastStudioId) {
      if (isStudio && activeTab !== "studioTexts") {
        switchTab("studioTexts");
      }
    }
    lastStudioId = curStudioId;

    document.getElementById("titleText").textContent = `STORM TRANSLATE GAMES AGENT ${appState.version}`;
    document.title = "STORM TRANSLATE GAMES AGENT";
    const sbBrand = document.getElementById("sbBrand");
    if (sbBrand) sbBrand.textContent = `STORM TRANSLATE GAMES AGENT ${appState.version}`;
    const sbTel = document.getElementById("sbTelemetry");
    if (sbTel) sbTel.textContent = `Windows x64 | ${appState.is_portable ? tr("sys_mode_port") : tr("sys_mode_inst")}`;
    const rs = appState.rules_stats || {};
    renderSidebarStatusCard();
    const sbSum = document.getElementById("sbSummary");
    if (sbSum) sbSum.textContent = `${(appState.settings && appState.settings.target_level) || "Q18"} / ${rs.gates_count || 56}G / ${rs.rules_count || 3560}`;
    document.getElementById("badgeLib").textContent = String((appState.library || []).length);
    const bls = document.getElementById("badgeLibStudio");
    if (bls) bls.textContent = String((appState.library || []).length);
    document.getElementById("libSub").textContent = `${appState.settings.translate_root || ""} (${(appState.library || []).length})`;

    renderLevelPills();
    renderSettingsPickers();
    renderHistory();
    renderLibrary();

    const syncDot = document.getElementById("syncDot");
    const syncText = document.getElementById("syncText");
    const refSvg = document.getElementById("refreshSvg");
    const prog = document.getElementById("progressBanner");
    const dbar = document.getElementById("dispatchBar");
    const hero = document.getElementById("heroDropzone");

    if (sess && sess.is_running) {
      syncDot.classList.add("running");
      syncText.textContent = tr("status_running");
      refSvg.classList.add("spinning");
      prog.classList.remove("hidden");
      document.getElementById("progressStage").textContent = sess.progress_stage || "";
      document.getElementById("progressPct").textContent = `${sess.progress_pct || 0}%`;
      document.getElementById("progressFill").style.width = `${sess.progress_pct || 0}%`;
    } else {
      syncDot.classList.remove("running");
      syncText.textContent = tr("status_ready");
      refSvg.classList.remove("spinning");
      prog.classList.add("hidden");
    }

    if (sess && !isStudio) {
      hero.classList.add("compact");
      dbar.classList.remove("hidden");
      const selIss = (sess.issues || []).filter((i) => i.selected).length;
      const selSh = (sess.screenshots || []).filter((s) => s.selected).length;
      const lvlInfo = getHonestLevelInfo(sess);
      const selText = `${tr("selected_lbl")}: ${tr("sel_issues_lbl")} ${selIss} | ${tr("sel_shots_lbl")} ${selSh}`;
      const scorePart = `(${Math.round(sess.overall_score || 0)}/100)`;
      document.getElementById("dispatchGameTitle").textContent = `${sess.game_title} [${sess.platform}]`;
      document.getElementById("dispatchCounts").innerHTML =
        `<span>${esc(selText)}</span> <span class="lvl-honest-badge ${lvlInfo.cls}">${esc(lvlInfo.label)}</span> <span class="tabular">${esc(scorePart)}</span>`;
      document.getElementById("badgeShots").textContent = String((sess.screenshots || []).length);
      document.getElementById("badgeIssues").textContent = String((sess.issues || []).length);
      const badgeLvl = document.getElementById("badgeLevel");
      badgeLvl.textContent = lvlInfo.label;
      badgeLvl.className = `nav-badge ${lvlInfo.cls}`;
      if (activeTab === "overview") renderOverviewSummary(sess);
      else if (activeTab === "screenshots") renderScreenshots(sess);
      else if (activeTab === "issues") renderIssues(sess);
      else if (activeTab === "gates") renderGates(sess);
      else if (activeTab === "console") renderConsole(sess);
      if (lbShotId && !document.getElementById("lightboxModal").classList.contains("hidden")) {
        renderLightboxContent(sess);
      }
    } else {
      dbar.classList.add("hidden");
      if (!sess) {
        hero.classList.remove("compact");
        const ov = document.getElementById("overviewSummary");
        ov.innerHTML = "";
        ov.classList.add("hidden");
        document.getElementById("shotsGrid").innerHTML = `<div class="empty-state">${esc(tr("empty_shots"))}</div>`;
        document.getElementById("issuesList").innerHTML = `<div class="empty-state">${esc(tr("empty_issues"))}</div>`;
        document.getElementById("gatesGrid").innerHTML = "";
        document.getElementById("dimsGrid").innerHTML = "";
        document.getElementById("consoleBox").innerHTML = "";
        document.getElementById("gatesSub").textContent = "";
        document.getElementById("scorecardOverallPill").textContent = "0 / 100";
        document.getElementById("badgeShots").textContent = "0";
        document.getElementById("badgeIssues").textContent = "0";
        const badgeLvl = document.getElementById("badgeLevel");
        badgeLvl.textContent = "Q0";
        badgeLvl.className = "nav-badge";
        updateShotsHeading(null);
      }
    }

    // Studio render
    const sbar = document.getElementById("studioBar");
    const stBatchEl = document.getElementById("stBatchDossierCard");
    if (stBatchEl && isStudio) {
      renderBatchDossierCard(appState.batch_dossiers || [], stBatchEl);
    }
    if (sp && isStudio) {
      sbar.classList.remove("hidden");
      document.getElementById("studioEmptyTexts").classList.add("hidden");
      document.getElementById("studioTextsWrap").classList.remove("hidden");
      document.getElementById("stBarTitle").innerHTML = `${esc(sp.title)} <span class="pill-tag">${esc(sp.platform)}</span> <span class="pill-tag">${esc(sp.engine)}</span>`;
      document.getElementById("stBarSub").textContent = `${sp.stats.translated_texts}/${sp.stats.total_texts} ${tr("lbl_texts")} | ${sp.stats.total_textures} ${tr("lbl_textures")} | ${sp.stats.total_media} ${tr("lbl_media")} | ${sp.stats.region_count} ${tr("lbl_region")} | ${sp.stats.bugs_count} ${tr("dos_bugs_1g")}`;
      const bsel = document.getElementById("stBranchSelect");
      bsel.innerHTML = (sp.branches || []).map((b) =>
        `<option value="${esc(b.name)}" ${b.name === sp.active_branch ? "selected" : ""}>${esc(b.name)}</option>`
      ).join("");
      document.getElementById("btnStUndo").textContent = `${tr("undo")} (${sp.undo_count || 0})`;
      document.getElementById("btnStRedo").textContent = `${tr("redo")} (${sp.redo_count || 0})`;
      document.getElementById("badgeStTexts").textContent = String(sp.stats.total_texts);
      document.getElementById("badgeStTex").textContent = String(sp.stats.total_textures);
      document.getElementById("badgeStMedia").textContent = String(sp.stats.total_media);
      const reRep = sp.re_report;
      const badgeRe = document.getElementById("badgeStRe");
      if (badgeRe) badgeRe.textContent = reRep ? String((reRep.pointer_tables || []).length + (reRep.virtual_files || []).length) : "0";
      document.getElementById("badgeStRegion").textContent = String(sp.stats.region_count);
      document.getElementById("badgeStBugs").textContent = String(sp.stats.bugs_count);
      document.getElementById("badgeStBranches").textContent = String((sp.branches || []).length);
      if (activeTab === "studioTexts") renderStudioTexts(sp);
      else if (activeTab === "studioTextures") renderStudioTextures(sp);
      else if (activeTab === "studioMedia") renderStudioMedia(sp);
      else if (activeTab === "studioRe") renderStudioRe(sp);
      else if (activeTab === "studioProtections") renderStudioProtections(sp);
      else if (activeTab === "studioBugs") renderStudioBugs(sp);
      else if (activeTab === "studioBranches") renderStudioBranches(sp);
      syncAllStormSelects();
    } else {
      sbar.classList.add("hidden");
      if (!sp) {
        document.getElementById("studioEmptyTexts").classList.remove("hidden");
        document.getElementById("studioTextsWrap").classList.add("hidden");
        document.getElementById("stTextsList").innerHTML = "";
        document.getElementById("stTexGrid").innerHTML = `<div class="empty-state">${esc(tr("st_empty"))}</div>`;
        document.getElementById("stMediaList").innerHTML = "";
        document.getElementById("stMediaDetail").innerHTML = "";
        document.getElementById("stRegionList").innerHTML = `<div class="empty-state">${esc(tr("st_empty"))}</div>`;
        document.getElementById("stBugsList").innerHTML = `<div class="empty-state">${esc(tr("st_empty"))}</div>`;
        document.getElementById("stBranchGrid").innerHTML = "";
        document.getElementById("stCommitList").innerHTML = "";
        document.getElementById("badgeStTexts").textContent = "0";
        document.getElementById("badgeStTex").textContent = "0";
        document.getElementById("badgeStMedia").textContent = "0";
        const badgeRe = document.getElementById("badgeStRe");
        if (badgeRe) badgeRe.textContent = "0";
        const reBox = document.getElementById("stReContent");
        if (reBox) reBox.innerHTML = `<div class="empty-state">${esc(tr("st_empty"))}</div>`;
      const dosEl = document.getElementById("stDossierCard");
      if (dosEl) { dosEl.classList.add("hidden"); dosEl.innerHTML = ""; }
      const bdEl = document.getElementById("stBuildDiagBanner");
      if (bdEl) { bdEl.classList.add("hidden"); bdEl.innerHTML = ""; }
      if (stBatchEl && !(appState.batch_dossiers && appState.batch_dossiers.length > 1)) {
        stBatchEl.classList.add("hidden"); stBatchEl.innerHTML = "";
      }
        document.getElementById("badgeStRegion").textContent = "0";
        document.getElementById("badgeStBugs").textContent = "0";
        document.getElementById("badgeStBranches").textContent = "0";
      }
    }

    const mainPinned = document.getElementById("mainPinned");
    if (mainPinned) {
      const anyPinned = !prog.classList.contains("hidden") || !dbar.classList.contains("hidden") || !sbar.classList.contains("hidden");
      mainPinned.classList.toggle("hidden", !anyPinned);
    }
  }

  function renderOverviewSummary(sess) {
    const el = document.getElementById("overviewSummary");
    el.classList.remove("hidden");
    const lvlInfo = getHonestLevelInfo(sess);
    const errCls = sess.summary_error_count > 0 ? "col-rose" : "col-emerald";
    const beyondCls = sess.summary_beyond_count > 0 ? "col-cyan" : "col-emerald";
    const allShots = sess.screenshots || [];
    const faultyShots = allShots.filter((s) => (s.error_count + s.warning_count + s.suspected_count) > 0);
    const cov = sess.coverage || {};
    const auditModeRaw = String(cov.audit_mode || "").trim();
    const auditMode = auditModeRaw || (sess.is_screenshot_only ? tr("cov_mode_shots") : sess.is_standalone_file ? tr("cov_mode_rom") : tr("cov_mode_full"));
    const textsExtracted = cov.texts_extracted ?? ((sess.dossier && sess.dossier.texts_total) || 0);
    const textsAudited = cov.texts_audited ?? 0;
    const texturesAudited = cov.textures_audited ?? ((sess.dossier && sess.dossier.textures_count) || 0);
    const binaryChecks = cov.binary_checks_run ?? 0;
    const liveScreens = cov.live_screens_captured ?? allShots.length;
    const ocrFrames = cov.ocr_frames_with_text ?? 0;
    const lqaChecks = cov.lqa_checks_run ?? 0;
    const stagesCompleted = Array.isArray(cov.stages_completed) ? cov.stages_completed.length : (Number(cov.stages_completed) || 0);
    const stagesSkipped = Array.isArray(cov.stages_skipped) ? cov.stages_skipped.length : (Number(cov.stages_skipped) || 0);
    const coverageStrip = `
      <div class="card hv-facet-field coverage-strip">
        <div class="coverage-head">
          <span class="coverage-title">${esc(tr("cov_title"))}</span>
          <span class="pill-tag">${esc(tr("cov_mode_lbl"))}: ${esc(auditMode)}</span>
        </div>
        <div class="coverage-grid">
          <div class="coverage-item">
            <span class="hv-field-label">${esc(tr("cov_texts_lbl"))}</span>
            <span class="coverage-val tabular">${textsAudited} / ${textsExtracted}</span>
          </div>
          <div class="coverage-item">
            <span class="hv-field-label">${esc(tr("cov_textures_lbl"))}</span>
            <span class="coverage-val tabular">${texturesAudited}</span>
          </div>
          <div class="coverage-item">
            <span class="hv-field-label">${esc(tr("cov_binary_lbl"))}</span>
            <span class="coverage-val tabular">${binaryChecks}</span>
          </div>
          <div class="coverage-item">
            <span class="hv-field-label">${esc(tr("cov_screens_lbl"))}</span>
            <span class="coverage-val tabular">${liveScreens} (${esc(tr("cov_ocr_lbl"))}: ${ocrFrames})</span>
          </div>
          <div class="coverage-item">
            <span class="hv-field-label">${esc(tr("cov_lqa_lbl"))}</span>
            <span class="coverage-val tabular">${lqaChecks}</span>
          </div>
          <div class="coverage-item">
            <span class="hv-field-label">${esc(tr("cov_stages_lbl"))}</span>
            <span class="coverage-val tabular">${stagesCompleted}${stagesSkipped ? ` (${esc(tr("cov_skipped_lbl"))}: ${stagesSkipped})` : ""}</span>
          </div>
        </div>
      </div>`;
    const pktNote = sess.last_fix_packet_dir
      ? `<div class="card" style="display:flex;align-items:center;justify-content:space-between;gap:12px;">
           <span class="issue-where">${esc(sess.last_fix_packet_dir)}</span>
           <button class="btn-3d btn-ghost btn-sm" id="btnOpenPacket" type="button">${esc(tr("open_folder"))}</button>
         </div>` : "";
    const shotsBlock = faultyShots.length
      ? `<div class="card"><div class="card-head"><h2 class="card-title">${esc(tr("shots_title_faulty"))} (${faultyShots.length})</h2><button class="btn-3d btn-ghost btn-sm" id="btnGoAllShots" type="button">${esc(tr("nav_screenshots"))} (${allShots.length})</button></div><div class="shots-grid">${faultyShots.slice(0, 12).map(shotCardHtml).join("")}</div></div>`
      : (sess.is_running
          ? `<div class="card"><div class="card-head"><h2 class="card-title">${esc(tr("shots_title_all"))} (${allShots.length})</h2><button class="btn-3d btn-ghost btn-sm" id="btnGoAllShots" type="button">${esc(tr("nav_screenshots"))} (${allShots.length})</button></div><div class="empty-state">${esc(tr("shots_scanning_wait"))}</div></div>`
          : (allShots.length
              ? `<div class="card"><div class="card-head"><h2 class="card-title">${esc(tr("shots_title_all"))} (${allShots.length})</h2><button class="btn-3d btn-ghost btn-sm" id="btnGoAllShots" type="button">${esc(tr("nav_screenshots"))} (${allShots.length})</button></div><div class="empty-state empty-ok">${esc(tr("shots_all_clean"))} (${allShots.length})</div></div>`
              : `<div class="empty-state">${esc(tr("empty_shots_standalone"))}</div>`));
    el.innerHTML = `
      <div class="kpi-grid">
        <div class="kpi-card"><div class="kpi-label">${esc(tr("kpi_level"))}</div><div class="kpi-value ${lvlInfo.colCls}">${esc(lvlInfo.label)}</div><div class="kpi-sub">${esc(sess.target_level)} | #${sess.rules_version_audited || "?"} / #${sess.rules_version_current}</div></div>
        <div class="kpi-card"><div class="kpi-label">${esc(tr("kpi_score"))}</div><div class="kpi-value tabular">${Math.round(sess.overall_score || 0)}<span style="font-size:14px;color:var(--muted)">/100</span></div><div class="kpi-sub">${esc(tr("gate_passed"))}: ${lvlInfo.passCnt} | ${esc(tr("gate_failed"))}: ${lvlInfo.failCnt}</div></div>
        <div class="kpi-card"><div class="kpi-label">${esc(tr("kpi_errors"))}</div><div class="kpi-value ${errCls} tabular">${sess.summary_error_count}</div><div class="kpi-sub">${esc(tr("lbl_warnings"))}: ${sess.summary_warning_count}</div></div>
        <div class="kpi-card"><div class="kpi-label">${esc(tr("kpi_beyond"))}</div><div class="kpi-value ${beyondCls} tabular">${sess.summary_beyond_count}</div><div class="kpi-sub">${esc(tr("kpi_beyond_sub"))}</div></div>
        <div class="kpi-card"><div class="kpi-label">${esc(tr("nav_screenshots"))}</div><div class="kpi-value tabular">${allShots.length}</div><div class="kpi-sub">${esc(tr("with_issues"))}: ${faultyShots.length}</div></div>
      </div>
      ${coverageStrip}
      <div id="qaBatchDossierCard" class="dossier-card hidden"></div>
      <div id="qaDossierCard" class="dossier-card hidden"></div>
      ${pktNote}
      ${shotsBlock}
    `;
    renderDossierCard(sess.dossier, document.getElementById("qaDossierCard"));
    const qaBatch = (sess.batch_queue && sess.batch_queue.length > 1) ? sess.batch_queue : ((appState && appState.batch_dossiers) || []);
    renderBatchDossierCard(qaBatch, document.getElementById("qaBatchDossierCard"));
    bindShotCardEvents(el);
    const goAll = document.getElementById("btnGoAllShots");
    if (goAll) goAll.onclick = () => switchTab("screenshots");
    const openPkt = document.getElementById("btnOpenPacket");
    if (openPkt) openPkt.onclick = () => sendIpc("open_fix_packet_dir");
  }

  function shotCardHtml(s) {
    const src = (showOverlay ? s.annotated_url : s.original_url) || s.original_url || "";
    return `
      <div class="shot-card ${s.error_count > 0 ? "has-err" : ""}">
        <div class="shot-thumb-wrap" data-open-shot="${esc(s.id)}">
          <img src="${esc(src)}" alt="${esc(s.filename)}" loading="lazy"/>
          <div class="shot-badges">
            ${s.error_count ? `<span class="sbadge sbadge-err">${esc(tr("badge_errors"))}: ${s.error_count}</span>` : ""}
            ${s.warning_count ? `<span class="sbadge sbadge-warn">${esc(tr("badge_warnings"))}: ${s.warning_count}</span>` : ""}
            ${s.suspected_count ? `<span class="sbadge sbadge-sus">${esc(tr("badge_cv"))}: ${s.suspected_count}</span>` : ""}
            ${(!s.error_count && !s.warning_count && !s.suspected_count) ? `<span class="sbadge sbadge-ok">${esc(tr("badge_ok"))}</span>` : ""}
          </div>
        </div>
        <div class="shot-foot">
          <div class="shot-info">
            <input type="checkbox" data-sel-shot="${esc(s.id)}" ${s.selected ? "checked" : ""}/>
            <div style="min-width:0"><div class="shot-name" title="${esc(s.filename)}">${esc(s.filename)}</div><div class="shot-dim">${s.width}x${s.height}</div></div>
          </div>
          <button class="btn-3d btn-ghost btn-sm" data-copy-shot="${esc(s.id)}" type="button">PNG</button>
        </div>
      </div>`;
  }

  function bindShotCardEvents(container) {
    container.querySelectorAll("[data-open-shot]").forEach((el) => { el.onclick = () => openLightbox(el.dataset.openShot); });
    container.querySelectorAll("[data-sel-shot]").forEach((el) => { el.onchange = () => sendIpc("toggle_screenshot_select", { id: el.dataset.selShot }); });
    container.querySelectorAll("[data-copy-shot]").forEach((el) => { el.onclick = () => sendIpc("copy_single_screenshot", { id: el.dataset.copyShot, orig: !showOverlay }); });
  }

  function renderScreenshots(sess) {
    updateShotsHeading(sess);
    const grid = document.getElementById("shotsGrid");
    const all = sess.screenshots || [];
    const list = shotsTabFilter === "faulty"
      ? all.filter((s) => (s.error_count + s.warning_count + s.suspected_count) > 0)
      : all;
    if (!list.length) {
      const isCleanFaulty = shotsTabFilter === "faulty" && all.length > 0;
      grid.innerHTML = `<div class="empty-state ${isCleanFaulty ? "empty-ok" : ""}">${esc(isCleanFaulty ? tr("shots_all_clean") : tr("empty_shots"))}</div>`;
      return;
    }
    grid.innerHTML = list.map(shotCardHtml).join("");
    bindShotCardEvents(grid);
  }

  function renderIssues(sess) {
    const list = document.getElementById("issuesList");
    const q = issueSearchText.trim().toLowerCase();
    const filtered = (sess.issues || []).filter((i) => {
      if (issueOriginFilter !== "all" && i.origin !== issueOriginFilter) return false;
      if (q && !`${i.code} ${i.gate} ${i.rule || ""} ${i.category} ${i.where_loc} ${i.message}`.toLowerCase().includes(q)) return false;
      return true;
    });
    if (!filtered.length) {
      list.innerHTML = `<div class="empty-state">${esc(tr("empty_issues"))}</div>`;
      return;
    }
    list.innerHTML = filtered.slice(0, 300).map((i) => {
      const shot = i.screenshot_id ? sess.screenshots.find((s) => s.id === i.screenshot_id) : null;
      const thumb = shot ? `<img class="issue-mini-thumb" data-open-shot="${esc(shot.id)}" src="${esc(shot.annotated_url || shot.original_url || "")}" alt=""/>` : "";
      const rulePill = i.rule ? `<button class="tag-pill tag-rule" data-rule="${esc(i.rule.replace("#", ""))}" type="button">${esc(i.rule)}</button>` : "";
      const originPill = i.origin === "beyond_rules" ? `<span class="tag-pill tag-beyond">${esc(tr("filter_beyond"))} ${esc(i.confidence)}%</span>` : i.origin === "manual" ? `<span class="tag-pill tag-manual">${esc(tr("filter_manual"))}</span>` : "";
      return `
        <div class="issue-card sev-${esc(i.severity)} origin-${esc(i.origin)}">
          <input type="checkbox" style="margin-top:4px" data-sel-issue="${esc(i.id)}" ${i.selected ? "checked" : ""}/>
          <div class="issue-body">
            <div class="issue-top"><span class="pin-pill">#${esc(i.pin_number)}</span><span class="tag-pill">${esc(i.gate)}</span><span class="tag-pill">${esc(i.code)}</span>${rulePill}${originPill}</div>
            <div class="issue-msg">${esc(i.message)}</div>
            <div class="issue-rec">${esc(i.recommendation)}</div>
            <div class="issue-where">${esc(i.where_loc)}</div>
          </div>${thumb}
        </div>`;
    }).join("");
    list.querySelectorAll("[data-sel-issue]").forEach((el) => { el.onchange = () => sendIpc("toggle_issue_select", { id: el.dataset.selIssue }); });
    list.querySelectorAll("[data-open-shot]").forEach((el) => { el.onclick = () => openLightbox(el.dataset.openShot); });
    list.querySelectorAll("[data-rule]").forEach((el) => {
      el.onclick = () => {
        const n = parseInt(el.dataset.rule, 10);
        if (n > 0) {
          document.getElementById("ruleModalTitle").textContent = `STORM #${n}`;
          document.getElementById("ruleModalBody").textContent = "...";
          openModal("ruleModal");
          sendIpc("get_rule_detail", { rule_num: n });
        }
      };
    });
  }

  function renderGates(sess) {
    const lvlInfo = getHonestLevelInfo(sess);
    document.getElementById("gatesSub").textContent =
      `${lvlInfo.label} / ${sess.target_level} | ${tr("gate_passed")}: ${lvlInfo.passCnt} | ${tr("gate_failed")}: ${lvlInfo.failCnt} | ${tr("gate_pending")}: ${lvlInfo.pendingCnt} | ${tr("gate_na")}: ${lvlInfo.naCnt}`;
    document.getElementById("gatesGrid").innerHTML = (sess.gates || []).map((g) => {
      const st = (g.status || "SKIPPED").toLowerCase().replace("/", "");
      return `<div class="gate-card st-${esc(st)}"><div class="gate-top"><span class="gate-id">${esc(g.id)}</span><span class="gate-status">${esc(gateStatusText(g.status))}</span></div><div class="gate-name">${esc(g.name_ru)}</div><div class="gate-tool">${esc(g.min_level)} | ${esc(g.tool)}</div></div>`;
    }).join("");
    document.getElementById("scorecardOverallPill").textContent = `${Math.round(sess.overall_score || 0)} / 100`;
    document.getElementById("dimsGrid").innerHTML = (sess.dimensions || []).map((d) =>
      `<div class="dim-row"><div class="dim-head"><span>${esc(d.name)}</span><span class="tabular">${Math.round(d.score || 0)}%</span></div><div class="dim-bar-track"><div class="dim-bar-fill" style="width:${Math.max(0, Math.min(100, d.score || 0))}%"></div></div></div>`
    ).join("");
  }

  function renderConsole(sess) {
    const box = document.getElementById("consoleBox");
    box.innerHTML = (sess.logs || []).slice(-400).map((l) => `<div class="log-line"><span class="log-ts">[${esc(l.ts)}]</span><span class="log-lvl-${esc(l.level)}">${esc(l.text)}</span></div>`).join("");
    box.scrollTop = box.scrollHeight;
  }

  function renderHistory() {
    const wrap = document.getElementById("sidebarHistory");
    const items = (appState && appState.history) || [];
    if (!items.length) {
      wrap.innerHTML = `<div style="font-size:11px;color:var(--muted);padding:8px 6px;">${esc(tr("history_empty"))}</div>`;
      return;
    }
    wrap.innerHTML = items.map((h) => `
      <button class="hist-item" data-snap="${esc(h.snapshot_path)}" title="${esc(h.game_title)}" type="button">
        <div class="hist-title">${esc(h.game_title)}</div>
        <div class="hist-meta"><span>${esc(h.platform)} | ${esc(h.achieved_level)}</span><span>${Math.round(h.overall_score)}/100</span></div>
        ${h.audited_at || h.timestamp ? `<div class="hist-meta"><span class="tabular">${esc(formatRegionalDate(h.audited_at || h.timestamp))}</span></div>` : ""}
      </button>`).join("");
    wrap.querySelectorAll("[data-snap]").forEach((el) => { el.onclick = () => sendIpc("load_history_item", { snapshot_path: el.dataset.snap }); });
  }

  function renderLibrary() {
    const grid = document.getElementById("libGrid");
    const q = libSearchText.trim().toLowerCase();
    const items = ((appState && appState.library) || []).filter((g) => !q || `${g.title} ${g.platform} ${g.level}`.toLowerCase().includes(q));
    if (!items.length) {
      grid.innerHTML = `<div class="empty-state">${esc(tr("empty_lib"))}</div>`;
      return;
    }
    grid.innerHTML = items.slice(0, 240).map((g) => `
      <div class="lib-card">
        <div class="lib-card-head"><div class="lib-title">${esc(g.title)}</div><span class="pill-tag">${esc(g.level)}</span></div>
        <div class="lib-meta"><span>${esc(g.platform)}</span><span>| PNG: ${g.captures_count}</span><span>| ${g.score != null ? Math.round(g.score) + "/100" : "-"}</span></div>
        <div style="display:flex;gap:6px;flex-wrap:wrap;">
          <button class="btn-3d btn-primary btn-sm" data-audit-path="${esc(g.path)}" type="button">${esc(tr("mode_qa"))}</button>
          <button class="btn-3d btn-cyan btn-sm" data-studio-path="${esc(g.path)}" type="button">${esc(tr("mode_studio"))}</button>
          <button class="btn-3d btn-ghost btn-sm" data-open-path="${esc(g.path)}" type="button">${esc(tr("open_folder"))}</button>
        </div>
      </div>`).join("");
    grid.querySelectorAll("[data-audit-path]").forEach((b) => { b.onclick = () => { updateSettingsField({ app_mode: "qa" }); switchTab("overview"); sendIpc("start_audit", { path: b.dataset.auditPath }); }; });
    grid.querySelectorAll("[data-studio-path]").forEach((b) => { b.onclick = () => { updateSettingsField({ app_mode: "studio" }); switchTab("studioTexts"); sendIpc("studio_open_paths", { path: b.dataset.studioPath }); }; });
    grid.querySelectorAll("[data-open-path]").forEach((b) => { b.onclick = () => sendIpc("open_path", { path: b.dataset.openPath }); });
  }

  /* ===== STUDIO RENDERERS ===== */
  const DEFAULT_ST_COLS = ["195px", "1fr", "1fr", "135px"];

  function applyStudioColWidths(cols) {
    const wrap = document.getElementById("studioTextsWrap");
    if (!wrap || !Array.isArray(cols) || cols.length !== 4) return;
    wrap.style.setProperty("--st-c0", cols[0]);
    wrap.style.setProperty("--st-c1", cols[1]);
    wrap.style.setProperty("--st-c2", cols[2]);
    wrap.style.setProperty("--st-c3", cols[3]);
    requestAnimationFrame(autoSizeAllStudioTextareas);
  }

  function autoSizeTextarea(ta) {
    if (!ta) return;
    ta.style.minHeight = "0px";
    ta.style.height = "0px";
    const needed = Math.max(44, ta.scrollHeight + 2);
    ta.style.height = "";
    ta.style.minHeight = `${needed}px`;
  }

  function autoSizeAllStudioTextareas() {
    const list = document.getElementById("stTextsList");
    if (!list) return;
    const tas = Array.from(list.querySelectorAll("textarea.stext-input"));
    if (!tas.length) return;
    for (const ta of tas) { ta.style.minHeight = "0px"; ta.style.height = "0px"; }
    const heights = tas.map((ta) => Math.max(44, ta.scrollHeight + 2));
    for (let i = 0; i < tas.length; i++) {
      tas[i].style.height = "";
      tas[i].style.minHeight = `${heights[i]}px`;
    }
  }

  function initStudioColumnResizers() {
    const wrap = document.getElementById("studioTextsWrap");
    const hdr = document.getElementById("stTextsHeader");
    if (!wrap || !hdr) return;
    try {
      const saved = JSON.parse(localStorage.getItem("storm_st_cols_v1") || "null");
      if (Array.isArray(saved) && saved.length === 4) applyStudioColWidths(saved);
    } catch (_) {}

    hdr.querySelectorAll(".col-resizer[data-col-idx]").forEach((handle) => {
      handle.addEventListener("dblclick", (e) => {
        e.preventDefault();
        localStorage.removeItem("storm_st_cols_v1");
        applyStudioColWidths(DEFAULT_ST_COLS);
      });
      handle.addEventListener("pointerdown", (e) => {
        if (e.button !== 0) return;
        e.preventDefault();
        const idx = Number(handle.dataset.colIdx);
        const cells = Array.from(hdr.querySelectorAll(".stext-th"));
        if (cells.length !== 4 || idx < 0 || idx > 2) return;
        const startWidths = cells.map((c) => Math.max(90, Math.round(c.getBoundingClientRect().width)));
        const startX = e.clientX;
        handle.classList.add("dragging");
        handle.setPointerCapture(e.pointerId);
        let curWidths = startWidths.slice();

        const onMove = (ev) => {
          const dx = ev.clientX - startX;
          const pairSum = startWidths[idx] + startWidths[idx + 1];
          const minW = idx === 0 ? 115 : 100;
          const wLeft = Math.max(minW, Math.min(pairSum - minW, Math.round(startWidths[idx] + dx)));
          const wRight = Math.max(minW, pairSum - wLeft);
          curWidths = startWidths.slice();
          curWidths[idx] = wLeft;
          curWidths[idx + 1] = wRight;
          applyStudioColWidths(curWidths.map((w) => `${w}px`));
        };
        const onUp = () => {
          handle.classList.remove("dragging");
          handle.removeEventListener("pointermove", onMove);
          handle.removeEventListener("pointerup", onUp);
          try {
            localStorage.setItem("storm_st_cols_v1", JSON.stringify(curWidths.map((w) => `${w}px`)));
          } catch (_) {}
        };
        handle.addEventListener("pointermove", onMove);
        handle.addEventListener("pointerup", onUp);
      });
    });
  }

  let dossierCollapsed = false;
  let batchFilterText = "";
  let lastBuildDiagObj = null;

  function renderDossierCard(d, el) {
    if (!el) return;
    if (!d) {
      el.classList.add("hidden");
      el.innerHTML = "";
      return;
    }
    el.classList.remove("hidden");
    const cells = [
      [tr("dos_platform"), `${d.platform || "-"} (${d.category || "-"})`],
      [tr("dos_cpu"), `${d.cpu || "-"} | ${d.endianness || "-"} | ${d.disasm_arch || "-"}`],
      [tr("dos_engine"), d.engine || "-"],
      [tr("dos_format"), d.format_or_mapper || "-"],
      [tr("dos_comp"), (d.compression && d.compression.length) ? d.compression.join(", ") : "-"],
      [tr("dos_packers"), (d.packers && d.packers.length) ? d.packers.join(", ") : "-"],
      [tr("dos_encodings"), (d.encodings && d.encodings.length) ? d.encodings.join(", ") : "-"],
      [tr("dos_size"), `${d.file_size_human || "-"}${d.sha256_short ? " | SHA: " + d.sha256_short : ""}`],
      [tr("dos_checksum"), d.checksum_status || "-"],
      [tr("dos_struct"), `${tr("dos_banks")}: ${d.banks_count || 0} | ${tr("dos_pointers")}: ${d.pointer_tables_count || 0} | ${tr("dos_vfiles")}: ${d.virtual_files_count || 0} | ${tr("dos_free")}: ${d.free_space_bytes || 0} ${tr("dos_bytes")} (${d.free_space_regions || 0})`],
      [tr("dos_assets"), `${tr("dos_texts")}: ${d.texts_total || 0} (${tr("dos_fixed")}: ${d.texts_fixed_slot || 0} / ${tr("dos_var_cmp")}: ${d.texts_variable_or_compressed || 0}) | ${tr("dos_textures")}: ${d.textures_count || 0} | ${tr("dos_media")}: ${d.media_count || 0} | ${tr("dos_drm")}: ${d.region_locks_count || 0} | ${tr("dos_bugs_1g")}: ${d.original_bugs_count || 0}`],
      [tr("dos_containers"), (d.containers_found && d.containers_found.length) ? d.containers_found.join(", ") : "-"],
      [tr("dos_cores"), (d.recommended_cores && d.recommended_cores.length) ? d.recommended_cores.join(", ") : "-"],
    ];
    const notesHtml = (d.processing_notes && d.processing_notes.length)
      ? `<div class="dossier-notes">${d.processing_notes.map((n) => `<div>- ${esc(n)}</div>`).join("")}</div>`
      : "";
    el.innerHTML = `
      <div class="dossier-head">
        <div class="dossier-title-row">
          <h3 class="dossier-title">${esc(tr("dos_title"))}: ${esc(d.title || "")}</h3>
          <span class="tag-pill">${esc(d.platform || "-")}</span>
          <span class="tag-pill">${esc(d.engine || "-")}</span>
          <span class="tag-pill">${esc(d.file_size_human || "")}</span>
        </div>
        <div class="dossier-actions">
          <button class="btn-3d btn-ghost btn-sm" data-dos-md="1" type="button">${esc(tr("dos_copy_md"))}</button>
          <button class="btn-3d btn-ghost btn-sm" data-dos-json="1" type="button">JSON</button>
          <button class="btn-3d btn-ghost btn-sm" data-dos-toggle="1" type="button">${esc(dossierCollapsed ? tr("dos_expand") : tr("dos_collapse"))}</button>
        </div>
      </div>
      ${dossierCollapsed ? "" : `<div class="dossier-grid">${cells.map(([k, v]) => `<div class="dossier-cell"><span class="dossier-k">${esc(k)}</span><span class="dossier-v">${esc(v)}</span></div>`).join("")}</div>${notesHtml}`}
    `;
    const btnMd = el.querySelector("[data-dos-md]");
    if (btnMd) btnMd.onclick = () => sendIpc("copy_dossier_markdown");
    const btnJ = el.querySelector("[data-dos-json]");
    if (btnJ) btnJ.onclick = () => sendIpc("copy_dossier_json");
    const btnTg = el.querySelector("[data-dos-toggle]");
    if (btnTg) btnTg.onclick = () => { dossierCollapsed = !dossierCollapsed; renderDossierCard(d, el); };
  }

  function renderBatchDossierCard(items, el) {
    if (!el) return;
    if (!items || items.length < 2) {
      el.classList.add("hidden");
      el.innerHTML = "";
      return;
    }
    el.classList.remove("hidden");
    const q = batchFilterText.trim().toLowerCase();
    const filtered = items.filter((it) => !q || `${it.name} ${it.platform} ${it.engine} ${it.format_or_mapper} ${(it.compression || []).join(" ")} ${(it.packers || []).join(" ")} ${it.containers_summary}`.toLowerCase().includes(q));
    const platCounts = {};
    let cdCount = 0;
    for (const it of items) {
      const p = it.platform || "Unknown";
      platCounts[p] = (platCounts[p] || 0) + 1;
      if ((it.containers_summary || "").includes("CD/DISC") || (it.containers_summary || "").includes("ISO")) cdCount++;
    }
    const topPlats = Object.entries(platCounts).sort((a, b) => b[1] - a[1]).slice(0, 4).map(([k, v]) => `${k}: ${v}`).join(" | ");
    el.innerHTML = `
      <div class="dossier-head">
        <div class="dossier-title-row">
          <h3 class="dossier-title">${esc(tr("batch_title"))} (${filtered.length} / ${items.length})</h3>
          <div class="batch-summary-pills">
            <span class="tag-pill">${esc(topPlats)}</span>
            ${cdCount ? `<span class="tag-pill">CD/DISC: ${cdCount}</span>` : ""}
          </div>
        </div>
        <div class="dossier-actions">
          <input class="storm-input" data-batch-filter="1" style="height:26px;max-width:190px;" placeholder="${esc(tr("search"))}" value="${esc(batchFilterText)}"/>
          <button class="btn-3d btn-ghost btn-sm" data-batch-md="1" type="button">${esc(tr("dos_copy_md"))}</button>
          <button class="btn-3d btn-ghost btn-sm" data-batch-json="1" type="button">JSON</button>
        </div>
      </div>
      <div class="batch-table-wrap">
        <table class="batch-table">
          <thead><tr>
            <th>${esc(tr("batch_col_game"))}</th>
            <th>${esc(tr("dos_platform"))}</th>
            <th>${esc(tr("dos_engine"))}</th>
            <th>${esc(tr("dos_format"))}</th>
            <th>${esc(tr("dos_comp"))}</th>
            <th>${esc(tr("dos_encodings"))}</th>
            <th>${esc(tr("dos_size"))}</th>
            <th>${esc(tr("dos_containers"))}</th>
            <th></th>
          </tr></thead>
          <tbody>
            ${filtered.slice(0, 300).map((it) => {
              const cp = [...(it.compression || []), ...(it.packers || [])].filter(Boolean).join(" / ") || "-";
              return `<tr>
                <td><b>${esc(it.name)}</b></td>
                <td>${esc(it.platform || "-")}</td>
                <td>${esc(it.engine || "-")}</td>
                <td>${esc(it.format_or_mapper || "-")}</td>
                <td>${esc(cp)}</td>
                <td>${esc((it.encodings || []).join(", ") || "-")}</td>
                <td class="tabular" style="white-space:nowrap">${esc(it.file_size_human || "-")}</td>
                <td>${esc(it.containers_summary || "-")}</td>
                <td><div class="batch-row-actions">
                  <button class="mini-pill-btn" data-open-batch-studio="${esc(it.path)}" type="button">${esc(tr("mode_studio"))}</button>
                  <button class="mini-pill-btn" data-open-batch-qa="${esc(it.path)}" type="button">QA</button>
                </div></td>
              </tr>`;
            }).join("")}
          </tbody>
        </table>
      </div>
    `;
    const inp = el.querySelector("[data-batch-filter]");
    if (inp) {
      inp.oninput = (e) => {
        const pos = e.target.selectionStart;
        batchFilterText = e.target.value;
        renderBatchDossierCard(items, el);
        const nextInp = el.querySelector("[data-batch-filter]");
        if (nextInp) {
          nextInp.focus();
          if (typeof pos === "number") nextInp.setSelectionRange(pos, pos);
        }
      };
    }
    const bMd = el.querySelector("[data-batch-md]");
    if (bMd) bMd.onclick = () => sendIpc("copy_batch_dossier_markdown");
    const bJson = el.querySelector("[data-batch-json]");
    if (bJson) bJson.onclick = () => sendIpc("copy_batch_dossier_json");
    el.querySelectorAll("[data-open-batch-studio]").forEach((btn) => {
      btn.onclick = () => sendIpc("studio_open_batch_item", { path: btn.dataset.openBatchStudio, mode: "studio" });
    });
    el.querySelectorAll("[data-open-batch-qa]").forEach((btn) => {
      btn.onclick = () => sendIpc("studio_open_batch_item", { path: btn.dataset.openBatchQa, mode: "qa" });
    });
  }

  function renderBuildDiagBanner(build) {
    const el = document.getElementById("stBuildDiagBanner");
    if (!el) return;
    if (!build || (build.success && !(build.skipped_count > 0))) {
      el.classList.add("hidden");
      el.innerHTML = "";
      return;
    }
    el.classList.remove("hidden");
    el.classList.toggle("is-warn", !!build.success);
    const title = build.success ? tr("bd_partial") : tr("bd_failed");
    const reason = build.failure_reason || "";
    const rec = build.recommendation || "";
    el.innerHTML = `
      <div style="min-width:0;flex:1;">
        <b>${esc(title)}</b>${reason ? `: ${esc(reason)}` : ""}
        ${rec ? `<div style="font-size:11px;opacity:.9;margin-top:2px;"><b>${esc(tr("bd_rec"))}:</b> ${esc(rec)}</div>` : ""}
      </div>
      <button class="btn-3d btn-ghost btn-sm" id="btnOpenBuildDiag" type="button">${esc(tr("bd_details"))} (${build.skipped_count || 0})</button>
    `;
    const btn = document.getElementById("btnOpenBuildDiag");
    if (btn) btn.onclick = () => openBuildDiagModal(build);
  }

  function openBuildDiagModal(build) {
    if (!build) return;
    lastBuildDiagObj = build;
    const titleEl = document.getElementById("buildDiagTitle");
    const bodyEl = document.getElementById("buildDiagBody");
    if (titleEl) titleEl.textContent = build.success ? tr("bd_partial") : tr("bd_failed");
    const rows = (build.skipped_details || []).map((d) => `
      <tr>
        <td class="tabular">${d.index ? "#" + d.index : "-"}</td>
        <td>${esc(d.location)}</td>
        <td class="tabular" style="white-space:nowrap">${d.byte_len}${d.max_bytes > 0 ? " / " + d.max_bytes : ""} B</td>
        <td>${esc(d.reason)}</td>
        <td>${esc(d.recommendation)}</td>
      </tr>`).join("");
    bodyEl.innerHTML = `
      ${build.output_path ? `<div class="build-diag-box"><div class="build-diag-label">${esc(tr("bd_output"))}</div><div class="dossier-v">${esc(build.output_path)}</div></div>` : ""}
      ${build.failure_reason ? `<div class="build-diag-box box-err"><div class="build-diag-label">${esc(tr("bd_reason"))}</div><div>${esc(build.failure_reason)}</div></div>` : ""}
      ${build.recommendation ? `<div class="build-diag-box box-rec"><div class="build-diag-label">${esc(tr("bd_rec"))}</div><div>${esc(build.recommendation)}</div></div>` : ""}
      ${rows ? `<div class="batch-table-wrap"><table class="batch-table"><thead><tr><th>#</th><th>${esc(tr("col_meta"))}</th><th>B</th><th>${esc(tr("bd_reason"))}</th><th>${esc(tr("bd_rec"))}</th></tr></thead><tbody>${rows}</tbody></table></div>` : ""}
    `;
    openModal("buildDiagModal");
  }

  window.__stormShowBuildReport = (b) => {
    renderBuildDiagBanner(b);
    openBuildDiagModal(b);
  };

  function renderStudioTexts(sp) {
    renderDossierCard(sp.dossier, document.getElementById("stDossierCard"));
    renderBuildDiagBanner(sp.last_build);
    const infoEl = document.getElementById("stRomInfoBanner");
    if (infoEl) {
      if (sp.rom_info) {
        infoEl.textContent = sp.rom_info;
        infoEl.classList.remove("hidden");
      } else {
        infoEl.classList.add("hidden");
      }
    }
    const encSel = document.getElementById("stEncodingSelect");
    if (encSel && document.activeElement !== encSel) {
      encSel.value = sp.active_encoding || "auto";
    }
    const chkDupes = document.getElementById("chkStGroupDupes");
    if (chkDupes) chkDupes.checked = stGroupDupes;

    const allTexts = sp.texts || [];
    const fileSel = document.getElementById("stFileFilter");
    if (fileSel) {
      const files = Array.from(new Set(allTexts.map((t) => t.source_file).filter(Boolean))).sort();
      const prevF = stFileFilter;
      fileSel.innerHTML = `<option value="">${esc(tr("st_file_all"))} (${files.length})</option>` +
        files.map((f) => `<option value="${esc(f)}"${f === prevF ? " selected" : ""}>${esc(f.split(/[\\/]/).pop())}</option>`).join("");
      syncStormSelect(fileSel);
    }

    const progBar = document.getElementById("stProgressBar");
    if (progBar) {
      const st = sp.stats || {};
      const tot = st.total_texts || allTexts.length;
      if (tot > 0) {
        const trN = st.translated_texts || 0;
        const appN = st.approved_texts || 0;
        const wN = st.warning_texts || 0;
        const incN = st.inconsistent_texts || 0;
        const appPct = Math.round((appN / tot) * 100);
        const trOnlyPct = Math.max(0, Math.round(((trN - appN) / tot) * 100));
        const pct = Math.round((trN / tot) * 100);
        progBar.classList.remove("hidden");
        progBar.innerHTML = `
          <b>${esc(tr("st_progress_lbl"))}: ${pct}%</b>
          <div class="cat-prog-track"><div class="cat-prog-app" style="width:${appPct}%"></div><div class="cat-prog-tr" style="width:${trOnlyPct}%"></div></div>
          <span class="pill-tag tabular">${trN}/${tot}</span>
          <span class="pill-tag tabular col-emerald">${esc(tr("st_approved_lbl"))}: ${appN}</span>
          ${wN ? `<span class="pill-tag tabular col-amber">${esc(tr("lbl_warnings"))}: ${wN}</span>` : ""}
          ${incN ? `<span class="pill-tag tabular col-rose">${esc(tr("st_inc_lbl"))}: ${incN}</span>` : ""}
          <span class="pill-tag tabular">${esc(tr("st_gl_lbl"))}: ${(sp.glossary || []).length}</span>
          <span class="pill-tag tabular">TM: ${sp.tm_total_entries || 0}</span>
        `;
      } else {
        progBar.classList.add("hidden");
      }
    }

    const origToTrs = new Map();
    const trToOrigs = new Map();
    for (const t of allTexts) {
      const trKey = (t.translation || "").trim().toLowerCase();
      const origKey = (t.original || "").trim();
      if (!trKey || !origKey) continue;
      if (!trToOrigs.has(trKey)) trToOrigs.set(trKey, new Set());
      trToOrigs.get(trKey).add(origKey);
      const ok = origKey.toLowerCase();
      if (!origToTrs.has(ok)) origToTrs.set(ok, new Set());
      origToTrs.get(ok).add(trKey);
    }

    const q = stTextSearch.trim().toLowerCase();
    const filtered = allTexts.filter((t) => {
      if (stFileFilter && t.source_file !== stFileFilter) return false;
      if (stTextFilter === "untranslated" && t.translation.trim()) return false;
      if (stTextFilter === "translated" && !t.translation.trim()) return false;
      if (stTextFilter === "warn" && !t.warnings.length) return false;
      if (stTextFilter === "review" && t.review_state !== "review") return false;
      if (stTextFilter === "inconsistent") {
        const s = origToTrs.get((t.original || "").trim().toLowerCase());
        if (!t.translation.trim() || !s || s.size <= 1) return false;
      }
      if (stTextFilter === "collisions") {
        const trKey = (t.translation || "").trim().toLowerCase();
        const origSet = trKey ? trToOrigs.get(trKey) : null;
        if (!origSet || origSet.size <= 1) return false;
      }
      if (q && !`${t.original} ${t.translation} ${t.location} ${t.source_file} ${t.context}`.toLowerCase().includes(q)) return false;
      return true;
    });

    const fullCounts = new Map();
    for (const t of filtered) {
      if (!t.original.trim()) continue;
      const gKey = JSON.stringify([t.original, t.translation]);
      fullCounts.set(gKey, (fullCounts.get(gKey) || 0) + 1);
    }
    let redundantCount = 0;
    for (const c of fullCounts.values()) {
      if (c > 1) redundantCount += (c - 1);
    }
    const dupeBadge = document.getElementById("stDupesCountBadge");
    if (dupeBadge) dupeBadge.textContent = redundantCount > 0 ? `(-${redundantCount})` : "";

    let displayRows = [];
    if (stGroupDupes) {
      const buckets = new Map();
      for (const t of filtered) {
        const origTrim = t.original.trim();
        const gKey = origTrim ? JSON.stringify([t.original, t.translation]) : `__id_${t.id}`;
        if (origTrim && stExpandedGroups.has(gKey)) {
          displayRows.push({ key: gKey, items: [t], groupSize: fullCounts.get(gKey) || 1, expanded: true });
        } else if (origTrim && buckets.has(gKey)) {
          buckets.get(gKey).items.push(t);
        } else {
          const row = { key: gKey, items: [t], groupSize: origTrim ? (fullCounts.get(gKey) || 1) : 1, expanded: false };
          if (origTrim) buckets.set(gKey, row);
          displayRows.push(row);
        }
      }
    } else {
      displayRows = filtered.map((t) => ({ key: `__id_${t.id}`, items: [t], groupSize: 1, expanded: false }));
    }

    const maxPage = Math.max(0, Math.ceil(displayRows.length / PAGE_SIZE) - 1);
    if (stTextPage > maxPage) stTextPage = maxPage;
    const slice = displayRows.slice(stTextPage * PAGE_SIZE, (stTextPage + 1) * PAGE_SIZE);
    stLastDisplaySliceIds = slice.flatMap((row) => row.items.map((x) => x.id));
    const list = document.getElementById("stTextsList");
    list.innerHTML = slice.length ? slice.map((row) => {
      const t = row.items[0];
      const tidsJson = JSON.stringify(row.items.map((x) => x.id));
      const trKey = (t.translation || "").trim().toLowerCase();
      const origSet = trKey ? trToOrigs.get(trKey) : null;
      const isCollision = !!(origSet && origSet.size > 1);
      const otherOrigs = isCollision
        ? Array.from(origSet).filter((o) => o !== t.original.trim()).slice(0, 6)
        : [];
      const dupeTitle = row.groupSize > 1
        ? filtered.filter((x) => JSON.stringify([x.original, x.translation]) === row.key).slice(0, 20).map((x) => x.location).join(", ")
        : "";
      const dupePill = (!row.expanded && row.items.length > 1)
        ? `<button class="tag-pill tag-dupe" data-toggle-group="${esc(row.key)}" type="button" title="${esc(dupeTitle)}">x${row.items.length} ${esc(tr("st_slots_short"))}</button>`
        : (row.expanded && row.groupSize > 1 && t.id === filtered.find((x) => JSON.stringify([x.original, x.translation]) === row.key)?.id
            ? `<button class="tag-pill tag-dupe" data-toggle-group="${esc(row.key)}" type="button">x${row.groupSize} ${esc(tr("st_slots_short"))} -</button>`
            : "");
      const locDisplay = (!row.expanded && row.items.length > 1)
        ? `${t.location} .. ${row.items[row.items.length - 1].location}`
        : `${t.location}${t.context ? ` - ${t.context}` : ""}`;
      const ptrPill = t.pointer_offset != null ? `<span class="tag-pill tag-ptr" title="${esc(tr("lbl_pointer"))} @0x${t.pointer_offset.toString(16).toUpperCase()}">${esc(tr("lbl_pointer"))}</span>` : "";
      const locHtml = t.offset != null
        ? `<div class="stext-meta-loc re-offset-link" data-jump-off="${t.offset}" title="${esc(locDisplay)}">${esc(locDisplay)}</div>`
        : `<div class="stext-meta-loc" title="${esc(locDisplay)}">${esc(locDisplay)}</div>`;
      const colBadge = isCollision
        ? `<div class="stext-collision" title="${esc(tr("st_collision_tip") + ": " + otherOrigs.join(" | "))}">${esc(tr("st_collision_lbl"))} (${origSet.size})</div>`
        : "";
      const glHits = (sp.glossary || []).filter((g) => g.source && t.original.toLowerCase().includes(g.source.toLowerCase())).slice(0, 4);
      const glPillsHtml = glHits.length
        ? `<div class="st-gl-pills">${glHits.map((g) => `<button class="st-gl-pill" data-insert-term="${esc(g.do_not_translate ? g.source : g.target)}" data-ins-row="${esc(t.id)}" type="button" title="${esc(g.note || g.source)}">${esc(g.source)} -&gt; ${esc(g.do_not_translate ? g.source : g.target)}</button>`).join("")}</div>`
        : "";
      const tmHits = (stFocusedRowId === t.id && stTmSuggestions.get(t.id)) || [];
      const tmStripHtml = tmHits.length
        ? `<div class="st-tm-strip">${tmHits.slice(0, 3).map((h) => `<div class="st-tm-hit" data-apply-tm="${esc(h.target)}" data-tm-row="${esc(t.id)}"><span><b>${h.score_pct}%</b> ${esc(h.target)}</span><span class="shot-dim">${esc(h.project_title || "")}</span></div>`).join("")}</div>`
        : "";
      const revCls = t.review_state === "approved" ? " is-approved" : (t.review_state === "review" ? " is-review" : "");
      return `
      <div class="stext-row st-${esc(t.status)}${revCls}">
        <div class="stext-meta">
          <div class="stext-meta-top"><b>#${t.index}</b><span class="tag-pill">${esc(t.encoding)}</span>${ptrPill}${dupePill}</div>
          ${locHtml}
          <div class="stext-meta-file" title="${esc(t.source_file)}">${esc(t.source_file)}</div>
        </div>
        <div class="stext-orig">${renderOrigWithCtrlTokens(t.original)}${glPillsHtml}</div>
        <div style="display:flex;flex-direction:column;min-width:0;">
          <textarea class="stext-input" data-st-tids="${esc(tidsJson)}" data-row-id="${esc(t.id)}" rows="1" placeholder="...">${esc(t.translation)}</textarea>
          ${tmStripHtml}
        </div>
        <div class="stext-status">
          <span class="tabular">${t.byte_len}${(t.max_bytes != null && t.max_bytes > 0) ? " / " + t.max_bytes : ""} B</span>
          <button class="st-tr-btn" data-tr-ids="${esc(tidsJson)}" type="button">${esc(tr("tr_row_btn"))}</button>
          <div class="st-rev-btns">
            <button class="st-rev-btn ${t.review_state === "approved" ? "active-app" : ""}" data-rev-id="${esc(t.id)}" data-rev-val="${t.review_state === "approved" ? "" : "approved"}" type="button" title="${esc(tr("row_approve"))}">${esc(tr("row_approve"))}</button>
            <button class="st-rev-btn ${t.review_state === "review" ? "active-rev" : ""}" data-rev-id="${esc(t.id)}" data-rev-val="${t.review_state === "review" ? "" : "review"}" type="button" title="${esc(tr("row_review"))}">${esc(tr("row_review"))}</button>
            <button class="st-rev-btn" data-vwf-id="${esc(t.id)}" type="button">VWF</button>
          </div>
          ${colBadge}
          ${(t.warnings || []).map((w) => `<div class="${t.status === "error" ? "stext-err" : "stext-warn"}">${esc(w)}</div>`).join("")}
        </div>
      </div>`;
    }).join("") : `<div class="empty-state">${esc(tr("st_empty"))}</div>`;

    list.querySelectorAll("[data-st-tids]").forEach((ta) => {
      ta.addEventListener("input", () => autoSizeTextarea(ta));
      ta.addEventListener("focus", () => {
        const rid = ta.dataset.rowId;
        if (rid && rid !== stFocusedRowId) {
          stFocusedRowId = rid;
          const rowObj = allTexts.find((x) => x.id === rid);
          if (rowObj && (appState.studio_project.tm_total_entries || 0) > 0 && !stTmSuggestions.has(rid)) {
            sendIpc("studio_tm_suggest", { id: rid, text: rowObj.original });
          }
        }
      });
      ta.addEventListener("keydown", (e) => {
        if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
          e.preventDefault();
          const rid = ta.dataset.rowId;
          ta.dispatchEvent(new Event("change"));
          if (rid) sendIpc("studio_set_review_state", { id: rid, state: "approved" });
          const allTas = Array.from(list.querySelectorAll("[data-st-tids]"));
          const idx = allTas.indexOf(ta);
          if (idx >= 0 && idx + 1 < allTas.length) allTas[idx + 1].focus();
        } else if (e.altKey && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
          e.preventDefault();
          const allTas = Array.from(list.querySelectorAll("[data-st-tids]"));
          const idx = allTas.indexOf(ta);
          const next = e.key === "ArrowDown" ? idx + 1 : idx - 1;
          if (next >= 0 && next < allTas.length) allTas[next].focus();
        }
      });
      ta.onchange = () => {
        let ids = [];
        try { ids = JSON.parse(ta.dataset.stTids || "[]"); } catch (_) {}
        if (ids.length > 1) {
          sendIpc("studio_edit_text_batch", { ids, value: ta.value });
        } else if (ids.length === 1) {
          sendIpc("studio_edit_text", { id: ids[0], value: ta.value });
        }
      };
    });
    list.querySelectorAll("[data-rev-id]").forEach((btn) => {
      btn.onclick = () => sendIpc("studio_set_review_state", { id: btn.dataset.revId, state: btn.dataset.revVal });
    });
    list.querySelectorAll("[data-vwf-id]").forEach((btn) => {
      btn.onclick = () => openVwfPreview(btn.dataset.vwfId);
    });
    list.querySelectorAll("[data-insert-term]").forEach((btn) => {
      btn.onclick = () => {
        const ta = list.querySelector(`textarea[data-row-id="${CSS.escape(btn.dataset.insRow)}"]`);
        if (ta) {
          const pos = ta.selectionStart ?? ta.value.length;
          ta.value = ta.value.slice(0, pos) + btn.dataset.insertTerm + ta.value.slice(pos);
          autoSizeTextarea(ta);
          ta.dispatchEvent(new Event("change"));
        }
      };
    });
    list.querySelectorAll("[data-apply-tm]").forEach((el) => {
      el.onclick = () => {
        sendIpc("studio_edit_text", { id: el.dataset.tmRow, value: el.dataset.applyTm });
      };
    });
    list.querySelectorAll("[data-toggle-group]").forEach((btn) => {
      btn.onclick = () => {
        const k = btn.dataset.toggleGroup;
        if (stExpandedGroups.has(k)) stExpandedGroups.delete(k);
        else stExpandedGroups.add(k);
        renderStudioTexts(sp);
      };
    });
    list.querySelectorAll("[data-jump-off]").forEach((el) => {
      el.onclick = () => {
        const off = Number(el.dataset.jumpOff) || 0;
        reHexOffset = off;
        switchTab("studioRe");
        requestReHex(off);
      };
    });
    list.querySelectorAll("[data-tr-ids]").forEach((btn) => {
      btn.onclick = () => {
        let ids = [];
        try { ids = JSON.parse(btn.dataset.trIds || "[]"); } catch (_) {}
        if (ids.length) {
          btn.disabled = true;
          btn.textContent = "...";
          sendIpc("studio_translate_texts", { ids });
        }
      };
    });
    requestAnimationFrame(autoSizeAllStudioTextareas);

    const pager = document.getElementById("stTextsPager");
    const countLabel = stGroupDupes && redundantCount > 0
      ? `${displayRows.length} (${filtered.length}) | ${stTextPage + 1} / ${maxPage + 1}`
      : `${filtered.length} | ${stTextPage + 1} / ${maxPage + 1}`;
    pager.innerHTML = `<span class="page-sub">${countLabel}</span>
      <div class="pager-btns">
        <button class="btn-3d btn-ghost pager-btn" id="stPrevPage" type="button"${stTextPage <= 0 ? " disabled" : ""}>&lt;</button>
        <button class="btn-3d btn-ghost pager-btn" id="stNextPage" type="button"${stTextPage >= maxPage ? " disabled" : ""}>&gt;</button>
      </div>`;
    const scrollTextsTop = () => {
      const scroller = document.querySelector(".main-scroll");
      const wrap = document.getElementById("studioTextsWrap");
      if (scroller && wrap) {
        scroller.scrollTo({ top: Math.max(0, wrap.offsetTop - 8), behavior: "smooth" });
      }
    };
    document.getElementById("stPrevPage").onclick = () => { if (stTextPage > 0) { stTextPage--; renderStudioTexts(sp); scrollTextsTop(); } };
    document.getElementById("stNextPage").onclick = () => { if (stTextPage < maxPage) { stTextPage++; renderStudioTexts(sp); scrollTextsTop(); } };
  }

  function renderStudioTextures(sp) {
    const grid = document.getElementById("stTexGrid");
    if (!sp.textures || !sp.textures.length) {
      grid.innerHTML = `<div class="empty-state">${esc(tr("st_empty"))}</div>`;
      return;
    }
    grid.innerHTML = sp.textures.map((tx) => {
      const imgUrl = tx.edited_url || tx.original_url || "";
      return `
        <div class="tex-card ${tx.is_modified ? "modified" : ""}">
          <div class="tex-thumb" data-edit-tex="${esc(tx.id)}"><img src="${esc(imgUrl)}" alt="${esc(tx.name)}"/></div>
          <div class="tex-foot">
            <div class="tex-name" title="${esc(tx.name)}">${esc(tx.name)}</div>
            <div class="shot-dim">${tx.width}x${tx.height} | ${esc(tx.format)}${tx.is_modified ? " | MOD" : ""}</div>
            <div class="tex-actions">
              <button class="btn-3d btn-primary btn-sm" data-edit-tex="${esc(tx.id)}" type="button">${esc(tr("edit"))}</button>
              <button class="btn-3d btn-ghost btn-sm" data-rep-tex="${esc(tx.id)}" type="button">PNG</button>
              ${tx.is_modified ? `<button class="btn-3d btn-ghost btn-sm" data-rev-tex="${esc(tx.id)}" type="button">${esc(tr("reset"))}</button>` : ""}
            </div>
          </div>
        </div>`;
    }).join("");
    grid.querySelectorAll("[data-edit-tex]").forEach((el) => { el.onclick = () => openTextureEditor(el.dataset.editTex); });
    grid.querySelectorAll("[data-rep-tex]").forEach((el) => { el.onclick = () => sendIpc("studio_replace_texture_file", { id: el.dataset.repTex }); });
    grid.querySelectorAll("[data-rev-tex]").forEach((el) => { el.onclick = () => sendIpc("studio_revert_texture", { id: el.dataset.revTex }); });
  }

  function openTextureEditor(texId) {
    const sp = appState && appState.studio_project;
    if (!sp) return;
    const tx = (sp.textures || []).find((x) => x.id === texId);
    if (!tx) return;
    texEdId = texId;
    texEdUndoStack = [];
    texEdRedoStack = [];
    document.getElementById("texEdTitle").textContent = `${tx.name} (${tx.width}x${tx.height})`;
    const canvas = document.getElementById("texEdCanvas");
    const ctx = canvas.getContext("2d");
    const onion = document.getElementById("texEdOnionImg");
    onion.src = tx.original_url || "";
    onion.style.opacity = "0";
    document.getElementById("texEdOnion").value = "0";

    const img = new Image();
    img.onload = () => {
      canvas.width = img.width;
      canvas.height = img.height;
      texEdZoom = img.width <= 160 ? 3 : 1;
      canvas.style.width = `${img.width * texEdZoom}px`;
      canvas.style.height = `${img.height * texEdZoom}px`;
      ctx.imageSmoothingEnabled = false;
      ctx.clearRect(0, 0, canvas.width, canvas.height);
      ctx.drawImage(img, 0, 0);
      extractTexPaletteSwatches(ctx, canvas.width, canvas.height);
      updateTexGridOverlay();
      openModal("texEditorModal");
    };
    img.src = tx.edited_url || tx.original_url || "";
  }

  function extractTexPaletteSwatches(ctx, w, h) {
    const bar = document.getElementById("texEdPaletteBar");
    if (!bar) return;
    const data = ctx.getImageData(0, 0, Math.min(w, 256), Math.min(h, 256)).data;
    const seen = new Set();
    const pal = [];
    for (let i = 0; i < data.length; i += 4) {
      if (data[i + 3] < 16) continue;
      const hex = "#" + [data[i], data[i + 1], data[i + 2]].map((v) => v.toString(16).padStart(2, "0")).join("");
      if (!seen.has(hex)) {
        seen.add(hex);
        pal.push(hex);
        if (pal.length >= 64) break;
      }
    }
    bar.innerHTML = pal.map((hex) => `<button class="tex-swatch" data-swatch="${hex}" style="background:${hex}" title="${hex}" type="button"></button>`).join("");
    bar.querySelectorAll("[data-swatch]").forEach((b) => {
      b.onclick = () => {
        document.getElementById("texEdColor").value = b.dataset.swatch;
        bar.querySelectorAll(".tex-swatch").forEach((x) => x.classList.toggle("active", x === b));
      };
    });
  }

  function updateTexGridOverlay() {
    const grid = document.getElementById("texEdGridOverlay");
    if (!grid) return;
    if (!texEdGridSize) {
      grid.classList.add("hidden");
      return;
    }
    grid.classList.remove("hidden");
    const step = texEdGridSize * texEdZoom;
    grid.style.backgroundSize = `${step}px ${step}px`;
  }

  function floodFillCanvas(ctx, w, h, sx, sy, hexColor) {
    const img = ctx.getImageData(0, 0, w, h);
    const d = img.data;
    const idx = (y, x) => (y * w + x) * 4;
    if (sx < 0 || sy < 0 || sx >= w || sy >= h) return;
    const s0 = idx(sy, sx);
    const tr = d[s0], tg = d[s0 + 1], tb = d[s0 + 2], ta = d[s0 + 3];
    const [nr, ng, nb] = hexToRgbTuple(hexColor);
    if (tr === nr && tg === ng && tb === nb && ta === 255) return;
    const stack = [[sx, sy]];
    const visited = new Uint8Array(w * h);
    while (stack.length) {
      const [x, y] = stack.pop();
      if (x < 0 || y < 0 || x >= w || y >= h) continue;
      const vi = y * w + x;
      if (visited[vi]) continue;
      const p = vi * 4;
      if (Math.abs(d[p] - tr) > 4 || Math.abs(d[p + 1] - tg) > 4 || Math.abs(d[p + 2] - tb) > 4 || Math.abs(d[p + 3] - ta) > 4) continue;
      visited[vi] = 1;
      d[p] = nr; d[p + 1] = ng; d[p + 2] = nb; d[p + 3] = 255;
      stack.push([x + 1, y], [x - 1, y], [x, y + 1], [x, y - 1]);
    }
    ctx.putImageData(img, 0, 0);
  }

  function drawBresenhamLine(ctx, x0, y0, x1, y1, color, sz) {
    ctx.fillStyle = color;
    let dx = Math.abs(x1 - x0), sx = x0 < x1 ? 1 : -1;
    let dy = -Math.abs(y1 - y0), sy = y0 < y1 ? 1 : -1;
    let err = dx + dy;
    while (true) {
      ctx.fillRect(x0 - Math.floor(sz / 2), y0 - Math.floor(sz / 2), sz, sz);
      if (x0 === x1 && y0 === y1) break;
      const e2 = 2 * err;
      if (e2 >= dy) { err += dy; x0 += sx; }
      if (e2 <= dx) { err += dx; y0 += sy; }
    }
  }

  const VWF_PRESETS = {
    nes:   { w: 224, lines: 4, mono: true,  charPx: 8 },
    snes:  { w: 224, lines: 4, mono: false, charPx: 7 },
    gb:    { w: 144, lines: 3, mono: true,  charPx: 8 },
    gba:   { w: 208, lines: 3, mono: false, charPx: 6 },
    md:    { w: 288, lines: 4, mono: true,  charPx: 8 },
    ps1:   { w: 288, lines: 4, mono: false, charPx: 7 },
    dos40: { w: 320, lines: 6, mono: true,  charPx: 8 },
    dos80: { w: 640, lines: 8, mono: true,  charPx: 8 },
    hd:    { w: 480, lines: 4, mono: false, charPx: 8 },
  };

  function measureVwfLinePx(line, preset) {
    const clean = line.replace(/\[[A-Za-z0-9_:/\- ]+\]|\{[A-Za-z0-9_]+\}|%\d*\$?[sdfuxXoc%]/g, "");
    if (preset.mono) return clean.length * preset.charPx;
    let px = 0;
    for (const ch of clean) {
      if (ch === " ") px += 3;
      else if ("ijlI!.,:;'|".includes(ch)) px += 3;
      else if ("ft()[]-".includes(ch)) px += 4;
      else if ("mMwWЖШЩЮФЫ".includes(ch)) px += 8;
      else if (ch.charCodeAt(0) > 0x2E80) px += 12;
      else px += 6;
    }
    return px;
  }

  function openVwfPreview(rowId) {
    const sp = appState && appState.studio_project;
    if (!sp || !(sp.texts || []).length) return;
    const row = (rowId && sp.texts.find((t) => t.id === rowId)) || sp.texts.find((t) => t.id === stFocusedRowId) || sp.texts[0];
    if (!row) return;
    vwfRowId = row.id;
    vwfPageIdx = 0;
    document.getElementById("vwfRowMeta").textContent = `#${row.index} | ${row.source_file} @ ${row.location} | ${row.encoding}`;
    document.getElementById("vwfOrigBox").textContent = row.original || "";
    document.getElementById("vwfTrEdit").value = row.translation || row.original || "";
    renderVwfBox();
    openModal("vwfPreviewModal");
  }

  function renderVwfBox() {
    const presetKey = document.getElementById("vwfPresetSel").value || "nes";
    const preset = VWF_PRESETS[presetKey] || VWF_PRESETS.nes;
    const boxW = Math.max(80, Number(document.getElementById("vwfWidthInp").value) || preset.w);
    const maxL = Math.max(1, Number(document.getElementById("vwfLinesInp").value) || preset.lines);
    const raw = document.getElementById("vwfTrEdit").value || "";
    const pages = raw.split(/\[WAIT\]/g);
    if (vwfPageIdx >= pages.length) vwfPageIdx = 0;
    const tabs = document.getElementById("vwfPageTabs");
    tabs.innerHTML = pages.length > 1
      ? pages.map((_, i) => `<button class="filter-chip ${i === vwfPageIdx ? "active" : ""}" data-vp="${i}" type="button">Page ${i + 1}</button>`).join("")
      : "";
    tabs.querySelectorAll("[data-vp]").forEach((b) => { b.onclick = () => { vwfPageIdx = Number(b.dataset.vp); renderVwfBox(); }; });

    const lines = (pages[vwfPageIdx] || "").replace(/^\n+|\n+$/g, "").split("\n");
    let anyOver = lines.length > maxL;
    const box = document.getElementById("vwfBox");
    box.style.width = `${Math.min(720, Math.max(180, boxW + 44))}px`;
    box.innerHTML = lines.map((ln, idx) => {
      const px = measureVwfLinePx(ln, preset);
      const ov = px > boxW || idx >= maxL;
      if (ov) anyOver = true;
      return `<div class="vwf-line ${ov ? "overflow" : ""}"><span>${esc(ln || " ")}</span><span class="vwf-line-px">${px}/${boxW}px</span></div>`;
    }).join("");
    const pill = document.getElementById("vwfStatusPill");
    pill.textContent = anyOver ? tr("vwf_overflow") : tr("vwf_ok");
    pill.className = `pill-tag tabular ${anyOver ? "col-rose" : "col-emerald"}`;
  }

  function renderCatHub(tabName) {
    const sp = appState && appState.studio_project;
    if (!sp) return;
    document.querySelectorAll("[data-cat-tab]").forEach((b) => b.classList.toggle("active", b.dataset.catTab === tabName));
    document.getElementById("catPaneTm").classList.toggle("hidden", tabName !== "tm");
    document.getElementById("catPaneGl").classList.toggle("hidden", tabName !== "gl");
    document.getElementById("catPaneQa").classList.toggle("hidden", tabName !== "qa");
    document.getElementById("catTmTotalPill").textContent = `${tr("cat_tm_total")}: ${sp.tm_total_entries || 0}`;
    if (tabName === "tm") {
      sendIpc("studio_tm_concordance", { query: document.getElementById("tmConcInput").value.trim() });
    } else if (tabName === "gl") {
      const terms = sp.glossary || [];
      document.getElementById("catGlTableWrap").innerHTML = terms.length
        ? `<table class="batch-table"><thead><tr><th>${esc(tr("cat_gl_src"))}</th><th>${esc(tr("cat_gl_tgt"))}</th><th>${esc(tr("cat_gl_note"))}</th><th>DNT</th><th></th></tr></thead><tbody>` +
          terms.map((t) => `<tr><td><b>${esc(t.source)}</b></td><td>${esc(t.target)}</td><td>${esc(t.note || "-")}</td><td>${t.do_not_translate ? "YES" : "-"}</td><td><button class="btn-3d btn-ghost btn-sm" data-del-gl="${esc(t.id)}" type="button">X</button></td></tr>`).join("") +
          `</tbody></table>`
        : `<div class="empty-state" style="padding:14px;">${esc(tr("st_empty"))}</div>`;
      document.querySelectorAll("[data-del-gl]").forEach((b) => { b.onclick = () => sendIpc("studio_glossary_delete", { id: b.dataset.delGl }); });
    } else if (tabName === "qa") {
      const qa = sp.cat_qa || {};
      const cells = [
        [tr("st_inc_lbl"), qa.inconsistent_groups || 0],
        [tr("st_gl_lbl"), qa.glossary_violations || 0],
        [tr("cat_qa_nums"), qa.number_mismatches || 0],
        [tr("cat_qa_brackets"), qa.bracket_mismatches || 0],
        [tr("cat_qa_spaces"), qa.space_issues || 0],
        [tr("st_approved_lbl"), qa.approved_count || 0],
        [tr("st_review_lbl"), qa.review_count || 0],
      ];
      document.getElementById("catQaSummaryGrid").innerHTML = cells.map(([k, v]) =>
        `<div class="dossier-cell"><div class="dossier-k">${esc(k)}</div><div class="dossier-v" style="font-size:16px;font-weight:800;">${v}</div></div>`
      ).join("");
    }
  }

  function renderStudioMedia(sp) {
    const list = document.getElementById("stMediaList");
    const detail = document.getElementById("stMediaDetail");
    if (!sp.media || !sp.media.length) {
      list.innerHTML = `<div class="empty-state">${esc(tr("st_empty"))}</div>`;
      detail.innerHTML = `<div class="empty-state">${esc(tr("st_empty"))}</div>`;
      return;
    }
    if (!stSelectedMediaId || !sp.media.some((m) => m.id === stSelectedMediaId)) stSelectedMediaId = sp.media[0].id;
    list.innerHTML = sp.media.map((m) => `
      <button class="media-item ${m.id === stSelectedMediaId ? "active" : ""}" data-mid="${esc(m.id)}" type="button">
        <div style="font-size:12px;font-weight:700">${esc(m.name)}</div>
        <div class="shot-dim">${esc(m.kind)} | ${esc(m.codec)} | ${m.duration_s.toFixed(1)}s | ${(m.cues || []).length} cues</div>
      </button>`).join("");
    list.querySelectorAll("[data-mid]").forEach((b) => { b.onclick = () => { stSelectedMediaId = b.dataset.mid; renderStudioMedia(sp); }; });

    const cur = sp.media.find((m) => m.id === stSelectedMediaId);
    const player = cur.media_url
      ? (cur.kind === "video" ? `<video class="media-preview" src="${esc(cur.media_url)}" controls></video>` : `<audio src="${esc(cur.media_url)}" controls style="width:100%"></audio>`)
      : `<button class="btn-3d btn-ghost btn-sm" id="btnOpenExtMedia" type="button">${esc(tr("open_folder"))}</button>`;
    detail.innerHTML = `
      <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;">
        <b>${esc(cur.name)}</b>
        <div style="display:flex;gap:6px;">
          <button class="btn-3d btn-cyan btn-sm" id="btnAutoTrSubs" type="button">${esc(tr("sub_auto_tr"))}</button>
          <button class="btn-3d btn-primary btn-sm" id="btnAddCue" type="button">+ Cue</button>
        </div>
      </div>
      ${player}
      <div style="display:flex;flex-direction:column;gap:6px;max-height:360px;overflow-y:auto;">
        ${(cur.cues || []).map((c, idx) => `
          <div class="cue-row">
            <input class="storm-input" style="height:28px;font-size:11px" data-cue-start="${idx}" value="${c.start_ms}"/>
            <input class="storm-input" style="height:28px;font-size:11px" data-cue-end="${idx}" value="${c.end_ms}"/>
            <div class="stext-orig" style="font-size:11px">${esc(c.original)}</div>
            <input class="storm-input" style="height:28px;font-size:11px" data-cue-tr="${idx}" value="${esc(c.translation)}"/>
            <span class="shot-dim ${c.cps > 17 ? "col-rose" : ""}">${c.cps} CPS</span>
          </div>`).join("")}
      </div>`;
    const extBtn = document.getElementById("btnOpenExtMedia");
    if (extBtn) extBtn.onclick = () => sendIpc("studio_open_media_external", { path: cur.file_path });
    const atrBtn = document.getElementById("btnAutoTrSubs");
    if (atrBtn) atrBtn.onclick = () => sendIpc("studio_translate_subtitles", { media_id: cur.id });
    document.getElementById("btnAddCue").onclick = () => sendIpc("studio_add_subtitle_cue", { media_id: cur.id });
    detail.querySelectorAll("[data-cue-tr],[data-cue-start],[data-cue-end]").forEach((inp) => {
      inp.onchange = () => {
        const nextCues = cur.cues.map((x) => Object.assign({}, x));
        const idx = Number(inp.dataset.cueTr ?? inp.dataset.cueStart ?? inp.dataset.cueEnd);
        if (inp.dataset.cueTr != null) nextCues[idx].translation = inp.value;
        if (inp.dataset.cueStart != null) nextCues[idx].start_ms = Number(inp.value) || 0;
        if (inp.dataset.cueEnd != null) nextCues[idx].end_ms = Number(inp.value) || 0;
        sendIpc("studio_edit_subtitles", { media_id: cur.id, cues: nextCues });
      };
    });
  }

  function requestReHex(offset) {
    reHexOffset = Math.max(0, Number(offset) || 0);
    sendIpc("studio_re_hex_view", { offset: reHexOffset, len: 256, arch: reHexArch, encoding: reHexEnc });
  }

  function renderStudioRe(sp) {
    const wrap = document.getElementById("stReContent");
    if (!wrap) return;
    const rep = sp && sp.re_report;
    if (!rep) {
      wrap.innerHTML = `<div class="empty-state">${esc(tr("re_no_binary"))}</div>`;
      return;
    }
    const fmtKb = (b) => b >= 1024 * 1024 ? `${(b / (1024 * 1024)).toFixed(2)} MB` : `${(b / 1024).toFixed(1)} KB`;
    const banksHtml = (rep.banks || []).map((b) =>
      `<button class="re-bank-cell re-cls-${esc(b.classification)}" data-re-jump="${b.offset}" title="Bank #${b.index} | 0x${b.offset.toString(16).toUpperCase()} | ${b.classification} | H=${b.entropy} | free=${b.free_bytes}B" type="button">${b.index}</button>`
    ).join("");
    const ptrHtml = (rep.pointer_tables || []).length
      ? rep.pointer_tables.map((t) => `<div class="re-item"><div class="re-item-mono"><b>${esc(t.id)}</b> 0x${t.table_offset.toString(16).toUpperCase()} | CPU 0x${t.cpu_addr.toString(16).toUpperCase()} | ${t.count} x ${t.ptr_width}B</div><button class="btn-3d btn-ghost btn-sm" data-re-jump="${t.table_offset}" type="button">HEX</button></div>`).join("")
      : `<div class="empty-state" style="padding:12px;">${esc(tr("st_empty"))}</div>`;
    const freeHtml = (rep.free_space_regions || []).length
      ? rep.free_space_regions.slice(0, 24).map((f) => `<div class="re-item"><div class="re-item-mono">0x${f.offset.toString(16).toUpperCase()} | ${f.length} B | fill=0x${f.fill_byte.toString(16).toUpperCase().padStart(2, "0")}${f.bank != null ? " | B" + f.bank : ""}</div><button class="btn-3d btn-ghost btn-sm" data-re-jump="${f.offset}" type="button">HEX</button></div>`).join("")
      : `<div class="empty-state" style="padding:12px;">${esc(tr("st_empty"))}</div>`;
    const vfQ = reVfSearch.trim().toLowerCase();
    const vfiles = (rep.virtual_files || []).filter((f) => !vfQ || `${f.path} ${f.kind}`.toLowerCase().includes(vfQ));
    const vfHtml = vfiles.length
      ? vfiles.slice(0, 80).map((f) => `<div class="re-item"><div class="re-item-mono" title="${esc(f.path)}"><span class="tag-pill">${esc(f.kind)}</span> ${esc(f.path)} (${f.size} B${f.lba != null ? " | LBA " + f.lba : ""})</div><div style="display:flex;gap:4px;"><button class="btn-3d btn-ghost btn-sm" data-re-jump="${f.offset}" type="button">HEX</button><button class="btn-3d btn-primary btn-sm" data-re-extract="${esc(f.path)}" type="button">${esc(tr("re_extract"))}</button></div></div>`).join("")
      : `<div class="empty-state" style="padding:12px;">${esc(tr("st_empty"))}</div>`;
    const ta = rep.tbl_audit;
    const tblHtml = ta ? `
      <div class="card">
        <div class="card-head"><h3 class="card-title">${esc(tr("re_tbl_audit"))}</h3><span class="pill-tag">${ta.cyrillic_upper_present}/33 + ${ta.cyrillic_lower_present}/33</span></div>
        ${ta.missing_cyrillic && ta.missing_cyrillic.length ? `<div class="issue-rec">${esc(tr("re_missing_glyphs"))}: ${esc(ta.missing_cyrillic.join(" "))}</div>` : `<div class="issue-rec col-emerald">66/66 OK</div>`}
        ${ta.dte_suggestions && ta.dte_suggestions.length ? `<div class="shot-dim" style="margin-top:6px;">DTE: ${esc(ta.dte_suggestions.join(", "))}</div>` : ""}
      </div>` : "";
    const autoRelHtml = (rep.auto_rel_hits || []).length ? `
      <div class="card">
        <div class="card-head"><h3 class="card-title">${esc(tr("st_rel_title"))}</h3></div>
        <div class="re-list">${rep.auto_rel_hits.slice(0, 6).map((h, i) => `<div class="re-item"><div class="re-item-mono"><b>${esc(h.word)}</b> ${esc(h.alphabet)} @0x${h.offset.toString(16).toUpperCase()} | ${esc(h.sample_preview)}</div><button class="btn-3d btn-emerald btn-sm" data-re-rel="${i}" type="button">${esc(tr("st_rel_apply"))}</button></div>`).join("")}</div>
      </div>` : "";
    const hexLines = reLastHex ? (reLastHex.hex_lines || []).join("\n") : "";
    const disLines = reLastHex ? (reLastHex.disasm_lines || []).join("\n") : "";

    wrap.innerHTML = `
      <div class="kpi-grid">
        <div class="kpi-card"><div class="kpi-label">CPU / ARCH</div><div class="kpi-value" style="font-size:18px">${esc(rep.cpu)}</div><div class="kpi-sub">${esc(rep.architecture)} | ${esc(rep.endianness)}</div></div>
        <div class="kpi-card"><div class="kpi-label">${esc(tr("re_format"))}</div><div class="kpi-value" style="font-size:15px">${esc(rep.format_name || "-")}</div><div class="kpi-sub">${fmtKb(rep.total_size)}</div></div>
        <div class="kpi-card"><div class="kpi-label">${esc(tr("re_checksum"))}</div><div class="kpi-value" style="font-size:15px">${esc(rep.checksum_status)}</div><div class="kpi-sub">${esc((rep.packers_detected || []).join(", ") || "-")}</div></div>
        <div class="kpi-card"><div class="kpi-label">${esc(tr("re_free_space"))}</div><div class="kpi-value col-emerald tabular" style="font-size:20px">${fmtKb(rep.free_space_total)}</div><div class="kpi-sub">${(rep.free_space_regions || []).length} caves</div></div>
        <div class="kpi-card"><div class="kpi-label">${esc(tr("re_ptrs_vfiles"))}</div><div class="kpi-value tabular" style="font-size:20px">${(rep.pointer_tables || []).length} / ${(rep.virtual_files || []).length}</div><div class="kpi-sub">${esc((rep.compression_blocks || []).slice(0, 2).join(", ") || "-")}</div></div>
      </div>
      ${autoRelHtml}
      ${banksHtml ? `<div class="card"><div class="card-head"><h3 class="card-title">${esc(tr("re_banks"))}</h3><span class="shot-dim">CODE / TEXT / GRAPHICS / COMPRESSED / FREE</span></div><div class="re-bank-bar">${banksHtml}</div></div>` : ""}
      <div class="re-grid-2">
        <div class="card"><div class="card-head"><h3 class="card-title">${esc(tr("re_ptr_tables"))}</h3></div><div class="re-list">${ptrHtml}</div></div>
        <div class="card"><div class="card-head"><h3 class="card-title">${esc(tr("re_free_space"))}</h3></div><div class="re-list">${freeHtml}</div></div>
      </div>
      ${tblHtml}
      <div class="card">
        <div class="card-head"><h3 class="card-title">${esc(tr("re_vfiles"))} (${vfiles.length})</h3><input class="storm-input" id="reVfSearch" style="height:28px;max-width:220px;" placeholder="${esc(tr("search"))}" value="${esc(reVfSearch)}"/></div>
        <div class="re-list">${vfHtml}</div>
      </div>
      <div class="card">
        <div class="card-head"><h3 class="card-title">${esc(tr("re_hex_disasm"))}</h3></div>
        <div class="re-hex-controls">
          <input class="storm-input" id="reHexOffInp" style="width:120px;height:30px;font-family:var(--mono-family);" value="0x${reHexOffset.toString(16).toUpperCase()}"/>
          <select class="storm-select" id="reHexArchSel" style="height:30px;">
            ${["auto", "6502", "65816", "z80", "m68k", "mips", "x86-16", "arm", "ppc", "sh2", "v810", "wasm"].map((a) => `<option value="${a}" ${reHexArch === a ? "selected" : ""}>${a.toUpperCase()}</option>`).join("")}
          </select>
          <select class="storm-select" id="reHexEncSel" style="height:30px;">
            ${["ascii", "cp866", "cp1251", "sjis", "tbl"].map((e) => `<option value="${e}" ${reHexEnc === e ? "selected" : ""}>${e.toUpperCase()}</option>`).join("")}
          </select>
          <button class="btn-3d btn-primary btn-sm" id="btnReHexGo" type="button">OK</button>
          <button class="btn-3d btn-ghost btn-sm" id="btnReHexPrev" type="button">&lt;</button>
          <button class="btn-3d btn-ghost btn-sm" id="btnReHexNext" type="button">&gt;</button>
        </div>
        <div class="re-hex-split">
          <pre class="re-pre" id="reHexDumpPre">${esc(hexLines || "...")}</pre>
          <pre class="re-pre" id="reDisasmPre">${esc(disLines || "...")}</pre>
        </div>
      </div>
    `;
    wrap.querySelectorAll("[data-re-jump]").forEach((b) => { b.onclick = () => requestReHex(Number(b.dataset.reJump) || 0); });
    wrap.querySelectorAll("[data-re-extract]").forEach((b) => { b.onclick = () => sendIpc("studio_re_extract_vfile", { path: b.dataset.reExtract }); });
    wrap.querySelectorAll("[data-re-rel]").forEach((b) => {
      b.onclick = () => {
        const h = rep.auto_rel_hits[Number(b.dataset.reRel)];
        if (h) sendIpc("studio_apply_rel_tbl", { tbl_content: h.tbl_content, label: `${h.word}_${h.alphabet}` });
      };
    });
    const vfs = document.getElementById("reVfSearch");
    if (vfs) vfs.oninput = (e) => {
      const pos = e.target.selectionStart;
      const vid = e.target.id;
      reVfSearch = e.target.value;
      renderStudioRe(sp);
      const nextVfs = vid ? document.getElementById(vid) : null;
      if (nextVfs) {
        nextVfs.focus();
        if (typeof pos === "number") nextVfs.setSelectionRange(pos, pos);
      }
    };
    document.getElementById("btnReHexGo").onclick = () => {
      const raw = document.getElementById("reHexOffInp").value.trim();
      const off = raw.startsWith("0x") || raw.startsWith("0X") ? parseInt(raw, 16) : parseInt(raw, 10);
      requestReHex(isNaN(off) ? 0 : off);
    };
    document.getElementById("btnReHexPrev").onclick = () => requestReHex(Math.max(0, reHexOffset - 256));
    document.getElementById("btnReHexNext").onclick = () => requestReHex(reHexOffset + 256);
    document.getElementById("reHexArchSel").onchange = (e) => { reHexArch = e.target.value; requestReHex(reHexOffset); };
    document.getElementById("reHexEncSel").onchange = (e) => { reHexEnc = e.target.value; requestReHex(reHexOffset); };
    syncAllStormSelects();
  }

  function renderStudioProtections(sp) {
    const wrap = document.getElementById("stRegionList");
    if (!sp.region_protections || !sp.region_protections.length) {
      wrap.innerHTML = `<div class="empty-state">${esc(tr("st_no_protections"))}</div>`;
      return;
    }
    wrap.innerHTML = sp.region_protections.map((rp) => `
      <div class="patch-card ${rp.enabled ? "enabled" : ""}">
        <input type="checkbox" style="margin-top:4px" data-reg-id="${esc(rp.id)}" ${rp.enabled ? "checked" : ""} ${rp.can_auto_patch ? "" : "disabled"}/>
        <div style="flex:1;min-width:0;">
          <div style="display:flex;gap:6px;align-items:center;flex-wrap:wrap;">
            <b>${esc(rp.title)}</b><span class="tag-pill">${esc(rp.kind)}</span><span class="tag-pill">${esc(rp.platform)}</span>
          </div>
          <div class="issue-rec" style="margin-top:4px;">${esc(rp.description)}</div>
          <div class="issue-rec" style="margin-top:3px;color:var(--text);">${esc(rp.guidance)}</div>
          ${(rp.patch_ops || []).map((op) => `<div class="patch-hex">0x${op.offset.toString(16).toUpperCase()}: ${esc(op.original_hex)} -> ${esc(op.replacement_hex)} (${esc(op.note)})</div>`).join("")}
        </div>
      </div>`).join("");
    wrap.querySelectorAll("[data-reg-id]").forEach((cb) => {
      cb.onchange = () => sendIpc("studio_toggle_region_patch", { id: cb.dataset.regId, enabled: cb.checked });
    });
  }

  function renderStudioBugs(sp) {
    const wrap = document.getElementById("stBugsList");
    if (!sp.original_bugs || !sp.original_bugs.length) {
      wrap.innerHTML = `<div class="empty-state">${esc(tr("st_no_bugs"))}</div>`;
      return;
    }
    wrap.innerHTML = sp.original_bugs.map((bf) => `
      <div class="patch-card ${bf.enabled ? "enabled" : ""}">
        <input type="checkbox" style="margin-top:4px" data-bug-id="${esc(bf.id)}" ${bf.enabled ? "checked" : ""} ${bf.can_auto_patch ? "" : "disabled"}/>
        <div style="flex:1;min-width:0;">
          <div style="display:flex;gap:6px;align-items:center;flex-wrap:wrap;">
            <b>${esc(bf.id)}</b><span class="tag-pill">${esc(bf.severity)}</span><span>${esc(bf.title)}</span>
          </div>
          <div class="issue-rec" style="margin-top:4px;">${esc(bf.description)}</div>
          <div class="issue-rec" style="margin-top:2px;"><b>1G:</b> ${esc(bf.root_cause)}</div>
          <div class="issue-rec" style="margin-top:2px;color:var(--emerald);">${esc(bf.fix_proposal)}</div>
        </div>
      </div>`).join("");
    wrap.querySelectorAll("[data-bug-id]").forEach((cb) => {
      cb.onchange = () => sendIpc("studio_toggle_bugfix", { id: cb.dataset.bugId, enabled: cb.checked });
    });
  }

  function renderStudioBranches(sp) {
    const bgrid = document.getElementById("stBranchGrid");
    bgrid.innerHTML = (sp.branches || []).map((b) => `
      <div class="branch-card ${b.is_active ? "active" : ""}">
        <div style="display:flex;justify-content:space-between;align-items:center;">
          <b>${esc(b.name)}</b>${b.is_active ? `<span class="pill-tag">${esc(tr("st_active_tag"))}</span>` : ""}
        </div>
        <div class="shot-dim">${esc(tr("lbl_texts"))}: ${b.modified_texts} | ${esc(tr("lbl_textures"))}: ${b.modified_textures} | ${esc(tr("lbl_subtitles"))}: ${b.modified_subtitles} | ${esc(tr("lbl_commits"))}: ${b.commits_count}</div>
        <div style="display:flex;gap:6px;flex-wrap:wrap;">
          ${!b.is_active ? `<button class="btn-3d btn-primary btn-sm" data-sw-br="${esc(b.name)}" type="button">${esc(tr("st_switch"))}</button>` : ""}
          ${!b.is_active ? `<button class="btn-3d btn-cyan btn-sm" data-mg-br="${esc(b.name)}" type="button">${esc(tr("st_merge"))}</button>` : ""}
          ${b.name !== "main" ? `<button class="btn-3d btn-ghost btn-sm" data-dl-br="${esc(b.name)}" type="button">X</button>` : ""}
        </div>
      </div>`).join("");
    bgrid.querySelectorAll("[data-sw-br]").forEach((el) => { el.onclick = () => sendIpc("studio_switch_branch", { name: el.dataset.swBr }); });
    bgrid.querySelectorAll("[data-mg-br]").forEach((el) => { el.onclick = () => sendIpc("studio_merge_branch", { from: el.dataset.mgBr }); });
    bgrid.querySelectorAll("[data-dl-br]").forEach((el) => { el.onclick = () => sendIpc("studio_delete_branch", { name: el.dataset.dlBr }); });

    const clist = document.getElementById("stCommitList");
    clist.innerHTML = (sp.commits || []).length ? sp.commits.map((c) => `
      <div class="dim-row" style="flex-direction:row;align-items:center;justify-content:space-between;">
        <div><b>${esc(c.message)}</b> <span class="shot-dim tabular">${esc(formatRegionalDate(c.timestamp))} | ${esc(tr("lbl_texts"))}: ${c.changed_texts} | ${esc(tr("lbl_textures"))}: ${c.changed_textures}</span></div>
        <button class="btn-3d btn-ghost btn-sm" data-res-c="${esc(c.id)}" type="button">${esc(tr("st_restore"))}</button>
      </div>`).join("") : `<div class="empty-state">${esc(tr("history_empty"))}</div>`;
    clist.querySelectorAll("[data-res-c]").forEach((el) => { el.onclick = () => sendIpc("studio_restore_commit", { commit_id: el.dataset.resC }); });
  }

  function openLightbox(shotId) {
    lbShotId = shotId;
    lbMode = "annotated";
    lbDrawEnabled = false;
    document.getElementById("lbBtnDraw").classList.remove("active");
    document.getElementById("lbStage").classList.remove("drawing");
    openModal("lightboxModal");
    if (appState && appState.active_session) renderLightboxContent(appState.active_session);
  }

  function renderLightboxContent(sess) {
    const shot = (sess.screenshots || []).find((s) => s.id === lbShotId);
    if (!shot) return;
    if (lbMode === "diff" && !shot.diff_url) lbMode = "annotated";
    document.getElementById("lbTitle").textContent = shot.filename;
    document.getElementById("lbMeta").textContent = `${shot.width}x${shot.height} | ${tr("badge_errors")}: ${shot.error_count} | ${tr("lbl_warnings")}: ${shot.warning_count} | ${tr("badge_cv")}: ${shot.suspected_count}`;
    const btnRef = document.getElementById("lbBtnRef");
    btnRef.classList.remove("hidden");
    btnRef.classList.toggle("is-missing", !shot.orig_ref_url);
    document.getElementById("lbBtnDiff").classList.toggle("hidden", !shot.diff_url);
    document.querySelectorAll("[data-lb-mode]").forEach((b) => b.classList.toggle("active", b.dataset.lbMode === lbMode));

    const lbImg = document.getElementById("lbImage");
    const lbMissing = document.getElementById("lbMissingRef");
    if (lbMode === "ref" && !shot.orig_ref_url) {
      lbImg.src = "";
      lbImg.classList.add("hidden");
      lbMissing.classList.remove("hidden");
      document.getElementById("lbMissingTitle").textContent = tr("lb_no_1g_title");
      document.getElementById("lbMissingSub").textContent = `${tr("lb_no_1g_sub")} qa/originals/${shot.filename}`;
    } else {
      lbMissing.classList.add("hidden");
      lbImg.classList.remove("hidden");
      lbImg.src = (lbMode === "clean" ? shot.original_url : lbMode === "ref" ? shot.orig_ref_url : lbMode === "diff" ? shot.diff_url : (shot.annotated_url || shot.original_url)) || "";
    }
    const noteEl = document.getElementById("lbNoteInput");
    if (document.activeElement !== noteEl) noteEl.value = shot.user_note || "";
    const linked = (sess.issues || []).filter((i) => i.screenshot_id === shot.id);
    document.getElementById("lbIssueList").innerHTML = linked.length
      ? linked.map((i) => `<div class="lb-issue-item"><b>#${i.pin_number} [${esc(i.code)}]</b><div style="margin-top:3px;">${esc(i.message)}</div></div>`).join("")
      : `<div class="empty-state" style="padding:14px;">${esc(tr("empty_issues"))}</div>`;
  }

  // Rust callbacks
  window.__stormPushState = (payload) => { appState = payload; renderState(); };
  window.__stormToast = (data) => { if (data && data.text) showToast(data.kind, data.text); };
  window.__stormDragOverlay = (active) => {
    const ov = document.getElementById("dragOverlay");
    if (ov) ov.classList.toggle("hidden", !active);
  };
  // Law 71 (G-DRAG-DROP-LIVE): block default WebView2 browser file navigation on dragover/drop;
  // actual filesystem paths are delivered via native Rust wry IDropTarget / WM_DROPFILES bridge.
  window.addEventListener("dragover", (e) => { e.preventDefault(); });
  window.addEventListener("drop", (e) => {
    e.preventDefault();
    window.__stormDragOverlay(false);
  });
  window.__stormRulesResult = (hits) => {
    const wrap = document.getElementById("rulesResults");
    wrap.innerHTML = (hits && hits.length) ? hits.map((h) => `<div class="rule-hit"><div class="rule-hit-title">${esc(h.title)}</div><div class="rule-hit-body">${esc(h.snippet)}</div></div>`).join("") : `<div class="empty-state">${esc(tr("empty_issues"))}</div>`;
  };
  window.__stormRuleDetail = (res) => { document.getElementById("ruleModalBody").textContent = (res && res.text) || ""; };
  window.__stormTranslateProgress = (p) => {
    const box = document.getElementById("trProgressBox");
    const btnCancel = document.getElementById("btnTrCancel");
    const btnStart = document.getElementById("btnTrStart");
    if (!box || !p) return;
    if (p.running) {
      box.classList.remove("hidden");
      if (btnCancel) btnCancel.classList.remove("hidden");
      if (btnStart) btnStart.disabled = true;
      const pct = p.total > 0 ? Math.round((p.done / p.total) * 100) : 0;
      document.getElementById("trProgressLabel").textContent = `${p.engine || ""} (${p.done}/${p.total})`;
      document.getElementById("trProgressPct").textContent = `${pct}%`;
      document.getElementById("trProgressFill").style.width = `${pct}%`;
    } else {
      if (btnCancel) btnCancel.classList.add("hidden");
      if (btnStart) btnStart.disabled = false;
      setTimeout(() => box.classList.add("hidden"), 600);
    }
  };
  window.__stormReHexResult = (res) => {
    if (!res) return;
    reLastHex = res;
    reHexOffset = res.offset || 0;
    const hp = document.getElementById("reHexDumpPre");
    const dp = document.getElementById("reDisasmPre");
    const oi = document.getElementById("reHexOffInp");
    if (hp) hp.textContent = (res.hex_lines || []).join("\n");
    if (dp) dp.textContent = (res.disasm_lines || []).join("\n");
    if (oi) oi.value = "0x" + reHexOffset.toString(16).toUpperCase();
  };
  window.__stormTmSuggestResult = (data) => {
    if (!data || !data.id) return;
    stTmSuggestions.set(data.id, data.suggestions || []);
    if (appState && appState.studio_project && activeTab === "studioTexts" && stFocusedRowId === data.id) {
      renderStudioTexts(appState.studio_project);
    }
  };
  window.__stormTmConcordanceResult = (entries) => {
    const wrap = document.getElementById("tmConcResults");
    if (!wrap) return;
    if (!entries || !entries.length) {
      wrap.innerHTML = `<div class="empty-state" style="padding:14px;">${esc(tr("st_empty"))}</div>`;
      return;
    }
    wrap.innerHTML = `<table class="batch-table"><thead><tr><th>${esc(tr("cat_gl_src"))}</th><th>${esc(tr("cat_gl_tgt"))}</th><th>Project</th><th>x</th></tr></thead><tbody>` +
      entries.map((e) => `<tr><td>${esc(e.source)}</td><td><b>${esc(e.target)}</b></td><td>${esc(e.project_title || "-")}</td><td class="tabular">${e.usage_count || 1}</td></tr>`).join("") +
      `</tbody></table>`;
  };
  window.__stormReplacePreviewCount = (res) => {
    const el = document.getElementById("frPreviewCount");
    if (!el || !res) return;
    el.textContent = res.ok ? String(res.count) : tr("lbl_error_short");
    el.title = res.error || "";
  };
  window.__stormReHexDiffResult = (rep) => {
    lastDiffReport = rep;
    const body = document.getElementById("reHexDiffBody");
    if (!body || !rep) return;
    if (rep.is_archive) {
      const rows = (rep.archive_changes || []).map((c) =>
        `<tr><td><span class="tag-pill">${esc(c.status)}</span></td><td>${esc(c.path)}</td><td class="tabular">${c.orig_size} -&gt; ${c.new_size} B</td><td class="tabular">${c.orig_crc.toString(16).toUpperCase()} -&gt; ${c.new_crc.toString(16).toUpperCase()}</td></tr>`
      ).join("");
      body.innerHTML = `<div style="margin-bottom:6px;"><b>${esc(rep.summary)}</b></div>` +
        (rows ? `<div class="batch-table-wrap"><table class="batch-table"><thead><tr><th>Status</th><th>Path</th><th>Size</th><th>CRC32</th></tr></thead><tbody>${rows}</tbody></table></div>` : "");
    } else {
      const hunks = (rep.hunks || []).map((h) =>
        `<div class="diff-hunk"><div><b>@0x${h.offset.toString(16).toUpperCase()}</b> (${h.length} B)</div><div class="diff-del">- ${esc(h.orig_hex)} | ${esc(h.orig_ascii)}</div><div class="diff-add">+ ${esc(h.patched_hex)} | ${esc(h.patched_ascii)}</div></div>`
      ).join("");
      body.innerHTML = `<div style="margin-bottom:6px;"><b>${esc(rep.summary)}</b></div>${hunks || "-"}`;
    }
  };

  const GUIDE_CHAPTERS = [
    {
      id: "qa",
      titleKey: "guide_ch_qa",
      img: "/guide/qa.png",
      jumpAction: "qa",
      jumpKey: "guide_jump_qa",
      pins: [
        { n: 1, x: 19.5, y: 14.5, bx: 0.7, by: 14.5, bw: 18.8, bh: 47.0, tKey: "guide_q1_t", dKey: "guide_q1_d" },
        { n: 2, x: 77.2, y: 4.8, bx: 77.2, by: 0.7, bw: 12.2, bh: 4.1, tKey: "guide_q2_t", dKey: "guide_q2_d" },
        { n: 3, x: 21.7, y: 6.5, bx: 21.7, by: 6.5, bw: 76.6, bh: 11.4, tKey: "guide_q3_t", dKey: "guide_q3_d" },
        { n: 4, x: 21.7, y: 19.5, bx: 21.7, by: 19.5, bw: 76.6, bh: 21.4, tKey: "guide_q4_t", dKey: "guide_q4_d" }
      ]
    },
    {
      id: "studio",
      titleKey: "guide_ch_studio",
      img: "/guide/studio.png",
      jumpAction: "studio",
      jumpKey: "guide_jump_studio",
      pins: [
        { n: 1, x: 19.5, y: 14.5, bx: 0.7, by: 14.5, bw: 18.8, bh: 52.0, tKey: "guide_st1_t", dKey: "guide_st1_d" },
        { n: 2, x: 21.7, y: 6.5, bx: 21.7, by: 6.5, bw: 76.6, bh: 11.6, tKey: "guide_st2_t", dKey: "guide_st2_d" },
        { n: 3, x: 21.7, y: 31.0, bx: 21.7, by: 31.0, bw: 76.6, bh: 14.0, tKey: "guide_st3_t", dKey: "guide_st3_d" },
        { n: 4, x: 21.7, y: 46.0, bx: 21.7, by: 46.0, bw: 76.6, bh: 48.0, tKey: "guide_st4_t", dKey: "guide_st4_d" }
      ]
    },
    {
      id: "settings",
      titleKey: "guide_ch_settings",
      img: "/guide/settings.png",
      jumpAction: "settings",
      jumpKey: "guide_jump_settings",
      pins: [
        { n: 1, x: 14.6, y: 15.8, bx: 14.6, by: 15.8, bw: 70.8, bh: 6.6, tKey: "guide_se1_t", dKey: "guide_se1_d" },
        { n: 2, x: 84.4, y: 24.4, bx: 15.6, by: 24.4, bw: 68.8, bh: 20.6, tKey: "guide_se2_t", dKey: "guide_se2_d" },
        { n: 3, x: 15.6, y: 46.8, bx: 15.6, by: 46.8, bw: 68.8, bh: 14.8, tKey: "guide_se3_t", dKey: "guide_se3_d" },
        { n: 4, x: 84.4, y: 63.4, bx: 15.6, by: 63.4, bw: 68.8, bh: 9.8, tKey: "guide_se4_t", dKey: "guide_se4_d" }
      ]
    }
  ];

  let guideSearchQuery = "";
  let guideGridObserver = null;

  function renderGuideView() {
    const root = document.getElementById("guideViewRoot");
    if (!root) return;
    const ch = GUIDE_CHAPTERS[guideChapterIdx] || GUIDE_CHAPTERS[0];
    const activePin = ch.pins[guidePinIdx] || ch.pins[0];
    const q = guideSearchQuery.trim().toLowerCase();
    const visiblePins = q
      ? ch.pins.filter((p) => (tr(p.tKey) + " " + tr(p.dKey)).toLowerCase().includes(q))
      : ch.pins;
    const quickTiles = [
      { id: "qa", ico: "var(--ico-cyan)", label: tr("mode_qa") },
      { id: "studio", ico: "var(--ico-violet)", label: tr("mode_studio") },
      { id: "settings", ico: "var(--ico-amber)", label: tr("settings_short") },
      { id: "library", ico: "var(--ico-emerald)", label: tr("nav_library") },
    ];
    root.innerHTML = `<div class="guide-shell">
      <div class="page-head">
        <div>
          <h1 class="page-title">${esc(tr("guide_title"))}</h1>
          <p class="page-sub">${esc(tr("guide_sub"))}</p>
        </div>
        <div class="guide-search-row">
          <input class="storm-input" id="guideSearchInput" type="text" value="${esc(guideSearchQuery)}" placeholder="${esc(tr("guide_search_ph"))}" aria-label="${esc(tr("guide_search_ph"))}"/>
          <button class="btn-3d btn-primary btn-sm" id="btnGuideJump" type="button">${esc(tr(ch.jumpKey))}</button>
        </div>
      </div>
      <div class="guide-tabs" role="tablist">
        ${GUIDE_CHAPTERS.map((c, i) => `<button class="guide-tab ${i === guideChapterIdx ? "active" : ""}" data-gch="${i}" type="button" role="tab" aria-selected="${i === guideChapterIdx ? "true" : "false"}">${esc(tr(c.titleKey))}</button>`).join("")}
      </div>
      <div class="hv-icon-grid" id="guideQuickGrid">
        ${quickTiles.map((qt) => `<button class="hv-icon-tile hv-facet-field" data-gquick="${qt.id}" type="button">
          <svg class="storm-ico" viewBox="0 0 24 24" fill="none" stroke="${qt.ico}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9" fill="${qt.ico}" fill-opacity="0.22"/><path d="M9 12l2 2 4-4"/></svg>
          <span class="hv-icon-label-slot"><span class="hv-icon-label">${esc(qt.label)}</span></span>
        </button>`).join("")}
      </div>
      <div class="guide-grid">
        <div class="guide-left-col">
          <div class="guide-shot-wrap">
            <img src="${ch.img}" alt="${esc(tr(ch.titleKey))}" draggable="false"/>
            ${ch.pins.map((p, i) => {
              return `<div class="guide-box ${i === guidePinIdx ? "active" : ""}" style="left:${p.bx}%;top:${p.by}%;width:${p.bw}%;height:${p.bh}%"></div>
                <button class="guide-pin ${i === guidePinIdx ? "active" : ""}" data-gpin="${i}" type="button" style="left:${p.x}%;top:${p.y}%" aria-label="${esc(tr(p.tKey))}">${p.n}</button>`;
            }).join("")}
          </div>
          <div class="guide-kb-strip hv-facet-field">
            <strong class="guide-kb-title hv-field-label">${esc(tr("guide_kb_title"))}:</strong>
            <span><kbd>F1</kbd> ${esc(tr("guide_kb_f1"))}</span>
            <span><kbd>&larr;/&rarr;</kbd> ${esc(tr("guide_kb_arrows"))}</span>
            <span><kbd>Esc</kbd> ${esc(tr("guide_kb_esc"))}</span>
            <span><kbd>Ctrl+Z/Y</kbd> ${esc(tr("guide_kb_undo"))}</span>
            <span><kbd>Ctrl+H</kbd> ${esc(tr("guide_kb_replace"))}</span>
          </div>
        </div>
        <div class="guide-steps">
          <div class="guide-steps-list">
            ${(visiblePins.length ? visiblePins : ch.pins).map((p) => {
              const idx = ch.pins.indexOf(p);
              return `<div class="guide-step-card hv-facet-field ${idx === guidePinIdx ? "active" : ""}" data-gpin="${idx}" role="button" tabindex="0" aria-pressed="${idx === guidePinIdx ? "true" : "false"}">
              <div class="guide-card-num">${p.n}</div>
              <div style="min-width:0">
                <h4 class="hv-field-label">${esc(tr(p.tKey))}</h4>
                <p>${esc(tr(p.dKey))}</p>
              </div>
            </div>`;
            }).join("")}
          </div>
          <div class="guide-nav-row">
            <button class="btn-3d btn-sm btn-ghost" id="btnGuidePrev" type="button">${esc(tr("guide_prev"))}</button>
            <span class="guide-counter tabular">${activePin.n} / ${ch.pins.length}</span>
            <button class="btn-3d btn-sm btn-primary" id="btnGuideNext" type="button">${esc(tr("guide_next"))}</button>
          </div>
        </div>
      </div>
    </div>`;
    const gSearch = document.getElementById("guideSearchInput");
    if (gSearch) {
      gSearch.oninput = (e) => {
        guideSearchQuery = e.target.value;
        const pos = e.target.selectionStart;
        renderGuideView();
        const fresh = document.getElementById("guideSearchInput");
        if (fresh) { fresh.focus(); try { fresh.setSelectionRange(pos, pos); } catch (_) {} }
      };
    }
    const qGrid = document.getElementById("guideQuickGrid");
    if (qGrid && window.StormUniformIconGrid) {
      if (guideGridObserver && typeof guideGridObserver.disconnect === "function") guideGridObserver.disconnect();
      guideGridObserver = window.StormUniformIconGrid.observe(qGrid);
    }
    root.querySelectorAll("[data-gquick]").forEach((b) => {
      b.onclick = () => {
        const target = b.dataset.gquick;
        if (target === "settings") { renderSettingsPickers(); openModal("settingsModal"); }
        else if (target === "studio") { updateSettingsField({ app_mode: "studio" }); switchTab("studioTexts"); }
        else if (target === "library") { switchTab("library"); }
        else { updateSettingsField({ app_mode: "qa" }); switchTab("overview"); }
      };
    });
    root.querySelectorAll("[data-gch]").forEach((b) => {
      b.onclick = () => { guideChapterIdx = Number(b.dataset.gch) || 0; guidePinIdx = 0; renderGuideView(); };
    });
    root.querySelectorAll("[data-gpin]").forEach((el) => {
      const act = () => { guidePinIdx = Number(el.dataset.gpin) || 0; renderGuideView(); };
      el.onclick = act;
      el.onkeydown = (e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); act(); } };
    });
    const prev = document.getElementById("btnGuidePrev");
    if (prev) prev.onclick = () => { guidePinIdx = (guidePinIdx - 1 + ch.pins.length) % ch.pins.length; renderGuideView(); };
    const next = document.getElementById("btnGuideNext");
    if (next) next.onclick = () => { guidePinIdx = (guidePinIdx + 1) % ch.pins.length; renderGuideView(); };
    const jump = document.getElementById("btnGuideJump");
    if (jump) jump.onclick = () => {
      if (ch.jumpAction === "settings") {
        renderSettingsPickers();
        openModal("settingsModal");
      } else if (ch.jumpAction === "studio") {
        updateSettingsField({ app_mode: "studio" });
        switchTab("studioTexts");
      } else {
        updateSettingsField({ app_mode: "qa" });
        switchTab("overview");
      }
    };
  }

  function setMobileDrawer(open) {
    mobileDrawerOpen = !!open;
    const sb = document.getElementById("sidebar");
    const sc = document.getElementById("sidebarScrim");
    if (sb) sb.classList.toggle("mobile-open", mobileDrawerOpen);
    if (sc) sc.classList.toggle("active", mobileDrawerOpen);
  }

  function selectLocalizedReleaseNotes(rawNotes, lang) {
    const text = String(rawNotes || "");
    if (!text.includes("<details")) return text;
    const langObj = (window.STORM_LANGS || []).find((l) => l.code === lang);
    const targetName = langObj ? langObj.endonym : (lang === "ru" ? "Русский" : "English");
    const re = /<details>\s*<summary>\s*(?:<[^>]+>)*([^<]+?)(?:<\/[^>]+>)*\s*<\/summary>([\s\S]*?)<\/details>/gi;
    let m;
    let fallbackEn = "";
    while ((m = re.exec(text)) !== null) {
      const heading = m[1].trim();
      const body = m[2].trim();
      if (heading.toLowerCase() === targetName.toLowerCase()) return body;
      if (heading.toLowerCase() === "english") fallbackEn = body;
    }
    return fallbackEn || text;
  }

  function renderReleaseMd(md) {
    const lines = String(md || "").split(/\r?\n/);
    let html = "";
    let inUl = false;
    for (const raw of lines) {
      const line = raw.trim();
      if (!line) { if (inUl) { html += "</ul>"; inUl = false; } continue; }
      if (line.startsWith("### ") || line.startsWith("## ") || line.startsWith("# ")) {
        if (inUl) { html += "</ul>"; inUl = false; }
        html += `<h4>${esc(line.replace(/^#+\s*/, ""))}</h4>`;
      } else if (line.startsWith("- ") || line.startsWith("* ")) {
        if (!inUl) { html += "<ul>"; inUl = true; }
        html += `<li>${esc(line.slice(2))}</li>`;
      } else if (!line.startsWith("<")) {
        if (inUl) { html += "</ul>"; inUl = false; }
        html += `<p>${esc(line.replace(/^>\s*/, ""))}</p>`;
      }
    }
    if (inUl) html += "</ul>";
    return html;
  }

  function renderUpdateModalMirror() {
    if (!activeUpdateInfo) return;
    const info = activeUpdateInfo;
    const hasSgw = !!info.sgw_download_url;
    const hasGh = !!info.github_download_url;
    if (selectedUpdateMirror === "storm" && !hasSgw && hasGh) selectedUpdateMirror = "github";
    if (selectedUpdateMirror === "github" && !hasGh && hasSgw) selectedUpdateMirror = "storm";
    document.querySelectorAll("[data-umir]").forEach((btn) => {
      const m = btn.dataset.umir;
      btn.classList.toggle("active", m === selectedUpdateMirror);
      btn.disabled = (m === "storm" && !hasSgw) || (m === "github" && !hasGh);
    });
    const sz = selectedUpdateMirror === "storm" ? (info.sgw_asset_size || info.asset_size) : (info.github_asset_size || info.asset_size);
    const mirName = selectedUpdateMirror === "storm" ? "STORM GAMES WORLD" : "GitHub";
    const chips = [`<span class="storm-upd-chip active">${esc(mirName)}</span>`];
    if (sz > 0) chips.push(`<span class="storm-upd-chip tabular">${esc(formatBytes(sz))}</span>`);
    if (info.published_at) chips.push(`<span class="storm-upd-chip tabular">${esc(formatRegionalDate(info.published_at))}</span>`);
    const metaBox = document.getElementById("updMetaChips");
    if (metaBox) metaBox.innerHTML = chips.join("");
  }

  function openUpdateModal(info) {
    if (!info) return;
    activeUpdateInfo = info;
    selectedUpdateMirror = info.source === "github" && info.github_download_url ? "github" : (info.sgw_download_url ? "storm" : "github");
    document.getElementById("updCurVer").textContent = String(info.current_version || (appState && appState.version) || "2.8.0").replace(/^[vV]/, "");
    document.getElementById("updNewVer").textContent = String(info.latest_version || "").replace(/^[vV]/, "");
    const localized = selectLocalizedReleaseNotes(info.notes || info.title || "", effectiveLang());
    document.getElementById("updNotesBox").innerHTML = renderReleaseMd(localized) || "-";
    document.getElementById("updProgWrap").classList.add("hidden");
    document.getElementById("updProgFill").style.width = "0%";
    const btn = document.getElementById("btnUpdDownload");
    if (btn) btn.disabled = false;
    const btnTxt = document.getElementById("btnUpdDownloadText");
    if (btnTxt) btnTxt.textContent = tr("upd_download");
    renderUpdateModalMirror();
    openModal("updateModal");
  }

  window.__stormShowExitConfirm = () => openModal("exitConfirmModal");
  window.__stormOpenAbout = () => {
    renderSettingsPickers();
    document.querySelectorAll("#settingsTabs .modal-tab-btn").forEach((x) => x.classList.toggle("active", x.dataset.spane === "spAbout"));
    document.querySelectorAll("#settingsModal .settings-pane").forEach((p) => p.classList.toggle("active", p.id === "spAbout"));
    renderAboutTab();
    openModal("settingsModal");
  };
  window.__stormWindowState = (st) => {
    if (!st) return;
    isWindowMaximized = !!st.maximized;
    syncWindowMaxIcon();
  };
  window.__stormOnBack = () => {
    if (activeDd) { closeActiveDropdown(); return true; }
    const open = Array.from(document.querySelectorAll(".modal-backdrop:not(.hidden)"));
    if (open.length) { open[open.length - 1].classList.add("hidden"); return true; }
    if (mobileDrawerOpen) { setMobileDrawer(false); return true; }
    openModal("exitConfirmModal");
    return true;
  };
  window.__stormUpdateCheckDone = (payload) => {
    if (!payload || !payload.info) return;
    const info = payload.info;
    const manual = !!payload.manual;
    const pill = document.getElementById("btnUpdatePill");
    if (info.has_update) {
      activeUpdateInfo = info;
      if (pill) pill.classList.remove("hidden");
      const skipped = appState && appState.settings && appState.settings.skipped_update_version;
      if (manual || !skipped || skipped !== info.latest_version) {
        openUpdateModal(info);
      }
    } else {
      if (pill) pill.classList.add("hidden");
      // Law 56: keep up-to-date completely silent; surface errors only on manual check.
      if (manual && info.error) showToast("error", tr("upd_err"));
    }
  };
  window.__stormUpdateProgress = (got, total, pct) => {
    const wrap = document.getElementById("updProgWrap");
    const fill = document.getElementById("updProgFill");
    const lbl = document.getElementById("updProgLabel");
    const bytesEl = document.getElementById("updProgBytes");
    if (wrap) wrap.classList.remove("hidden");
    if (fill) fill.style.width = `${pct || 0}%`;
    if (lbl) lbl.textContent = `${pct || 0}%`;
    if (bytesEl && total > 0) bytesEl.textContent = `${formatBytes(got)} / ${formatBytes(total)}`;
  };
  window.__stormUpdateDownloaded = (res) => {
    const btn = document.getElementById("btnUpdDownload");
    if (btn) btn.disabled = false;
    if (res && res.ok && res.path) {
      sendIpc("install_update", { path: res.path });
    } else {
      showToast("error", (res && res.error) || tr("upd_err"));
    }
  };

  window.__stormRelSearchResult = (hits) => {
    const wrap = document.getElementById("relSearchResults");
    if (!wrap) return;
    if (!hits || !hits.length) {
      wrap.innerHTML = `<div class="empty-state">${esc(tr("st_rel_empty"))}</div>`;
      return;
    }
    wrap.innerHTML = hits.map((h, i) => `
      <div class="rel-hit-card">
        <div style="min-width:0;flex:1;">
          <div><b>${esc(h.word)}</b> <span class="tag-pill">${esc(h.alphabet)}</span> <span class="shot-dim">0x${h.offset.toString(16).toUpperCase()} | base=0x${h.base_byte.toString(16).toUpperCase().padStart(2, "0")}</span></div>
          <div class="shot-dim" style="margin-top:3px;font-family:var(--mono-family);white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${esc(h.sample_preview)}</div>
        </div>
        <button class="btn-3d btn-emerald btn-sm" data-apply-rel="${i}" type="button">${esc(tr("st_rel_apply"))}</button>
      </div>`).join("");
    wrap.querySelectorAll("[data-apply-rel]").forEach((btn) => {
      btn.onclick = () => {
        const h = hits[Number(btn.dataset.applyRel)];
        if (h) {
          sendIpc("studio_apply_rel_tbl", { tbl_content: h.tbl_content, label: `${h.word}_${h.alphabet}` });
          closeModal("relSearchModal");
        }
      };
    });
  };

  document.addEventListener("DOMContentLoaded", () => {
    ["titlebarDragLeft", "titlebarDragMid"].forEach((id) => {
      document.getElementById(id).addEventListener("mousedown", (e) => { if (e.button === 0) sendIpc("window_drag"); });
    });
    document.getElementById("btnWinMin").onclick = () => sendIpc("window_minimize");
    document.getElementById("btnWinMax").onclick = () => sendIpc("window_toggle_maximize");
    document.getElementById("btnWinClose").onclick = () => sendIpc("window_hide_to_tray");
    document.getElementById("btnCloseGameTop").onclick = () => sendIpc("clear_active_game");
    document.getElementById("btnClearGameBar").onclick = () => sendIpc("clear_active_game");
    document.getElementById("btnPickFolderTop").onclick = () => sendIpc("pick_game_folder");
    document.getElementById("btnPickFolderSide").onclick = () => sendIpc("pick_game_folder");
    document.getElementById("btnRerunTop").onclick = () => sendIpc("rerun_audit");
    document.getElementById("btnSettings").onclick = () => { renderSettingsPickers(); openModal("settingsModal"); };
    document.getElementById("btnClearHistory").onclick = () => sendIpc("clear_history", { clear_active: true });

    document.getElementById("modeBtnQa").onclick = () => updateSettingsField({ app_mode: "qa" });
    document.getElementById("modeBtnStudio").onclick = () => updateSettingsField({ app_mode: "studio" });

    document.querySelectorAll(".nav-pill[data-tab]").forEach((btn) => { btn.onclick = () => switchTab(btn.dataset.tab); });

    document.getElementById("btnDropFolder").onclick = () => sendIpc("pick_game_folder");
    document.getElementById("btnDropFile").onclick = () => sendIpc("pick_game_file");
    document.getElementById("btnDropShots").onclick = () => sendIpc("pick_screenshots");
    document.getElementById("btnStDropFolder").onclick = () => sendIpc("pick_game_folder");
    document.getElementById("btnStDropFile").onclick = () => sendIpc("pick_game_file");

    document.getElementById("chkAllFiles").onchange = (e) => updateSettingsField({ all_files: e.target.checked });
    document.getElementById("chkBeyondRules").onchange = (e) => updateSettingsField({ run_beyond_rules: e.target.checked });
    document.getElementById("chkPyVisual").onchange = (e) => updateSettingsField({ run_spec_free_python_visual: e.target.checked });
    document.getElementById("btnCancelAudit").onclick = () => sendIpc("cancel_audit");

    // QA Dispatch Bar
    document.getElementById("btnCopyBundle").onclick = () => sendIpc("copy_all_bundle");
    document.getElementById("btnDispatchProject").onclick = () => sendIpc("dispatch_to_project");
    document.getElementById("btnDispatchAgy").onclick = () => sendIpc("dispatch_to_antigravity");
    document.getElementById("btnCopyText").onclick = () => sendIpc("copy_prompt_text");
    document.getElementById("btnCopyFiles").onclick = () => sendIpc("copy_screenshots_files");
    document.getElementById("btnCopySheet").onclick = () => sendIpc("copy_contact_sheet");
    document.getElementById("btnAutofix").onclick = () => sendIpc("run_autofix");

    // Studio Bar & Tools
    document.getElementById("stBranchSelect").onchange = (e) => sendIpc("studio_switch_branch", { name: e.target.value });
    document.getElementById("btnStUndo").onclick = () => sendIpc("studio_undo");
    document.getElementById("btnStRedo").onclick = () => sendIpc("studio_redo");
    document.getElementById("btnStCommit").onclick = () => { document.getElementById("commitMsgInput").value = ""; openModal("commitModal"); };
    document.getElementById("btnCommitSave").onclick = () => { sendIpc("studio_commit", { message: document.getElementById("commitMsgInput").value }); closeModal("commitModal"); };
    const btnBuild = document.getElementById("btnStBuild");
    if (btnBuild) btnBuild.onclick = () => sendIpc("studio_build_copy");
    const btnCopyBd = document.getElementById("btnCopyBuildDiag");
    if (btnCopyBd) {
      btnCopyBd.onclick = () => {
        if (!lastBuildDiagObj) return;
        const lines = [
          `# ${lastBuildDiagObj.success ? tr("bd_partial") : tr("bd_failed")}`,
          lastBuildDiagObj.failure_reason ? `- ${tr("bd_reason")}: ${lastBuildDiagObj.failure_reason}` : "",
          lastBuildDiagObj.recommendation ? `- ${tr("bd_rec")}: ${lastBuildDiagObj.recommendation}` : "",
          ...(lastBuildDiagObj.skipped_details || []).map((d) => `- #${d.index} ${d.location} (${d.byte_len}/${d.max_bytes} B): ${d.reason} | ${d.recommendation}`),
        ].filter(Boolean).join("\n");
        navigator.clipboard?.writeText(lines);
        showToast("success", tr("bd_copied"));
      };
    }
    document.getElementById("btnStTest").onclick = () => sendIpc("studio_test_build");
    document.getElementById("btnStAudit").onclick = () => sendIpc("studio_audit_build");
    document.getElementById("btnReExportIps").onclick = () => sendIpc("studio_export_patch", { format: "ips" });
    document.getElementById("btnReExportBps").onclick = () => sendIpc("studio_export_patch", { format: "bps" });
    const btnUps = document.getElementById("btnReExportUps");
    if (btnUps) btnUps.onclick = () => sendIpc("studio_export_patch", { format: "ups" });
    const btnApplyP = document.getElementById("btnReApplyPatch");
    if (btnApplyP) btnApplyP.onclick = () => sendIpc("studio_apply_patch_file");
    const btnDiff = document.getElementById("btnReRunDiff");
    if (btnDiff) btnDiff.onclick = () => sendIpc("studio_re_hex_diff");
    document.getElementById("btnReExportSpec").onclick = () => sendIpc("studio_export_romhack_spec");
    document.getElementById("btnStUnlockAll").onclick = () => sendIpc("studio_apply_all_safe_unlocks");
    document.getElementById("btnStCreateBranch").onclick = () => {
      const inp = document.getElementById("stNewBranchName");
      if (inp.value.trim()) { sendIpc("studio_create_branch", { name: inp.value.trim() }); inp.value = ""; }
    };
    document.getElementById("stTextSearch").oninput = (e) => { stTextSearch = e.target.value; stTextPage = 0; if (appState && appState.studio_project) renderStudioTexts(appState.studio_project); };
    document.querySelectorAll("[data-stf]").forEach((b) => {
      b.onclick = () => {
        stTextFilter = b.dataset.stf; stTextPage = 0;
        document.querySelectorAll("[data-stf]").forEach((x) => x.classList.toggle("active", x === b));
        if (appState && appState.studio_project) renderStudioTexts(appState.studio_project);
      };
    });
    document.getElementById("chkStGroupDupes").onchange = (e) => {
      stGroupDupes = !!e.target.checked;
      stTextPage = 0;
      if (appState && appState.studio_project) renderStudioTexts(appState.studio_project);
    };
    window.addEventListener("resize", () => {
      if (activeTab === "studioTexts") requestAnimationFrame(autoSizeAllStudioTextareas);
    });
    const fileSelEl = document.getElementById("stFileFilter");
    if (fileSelEl) fileSelEl.onchange = (e) => { stFileFilter = e.target.value; stTextPage = 0; if (appState && appState.studio_project) renderStudioTexts(appState.studio_project); };
    const reqFrPreview = () => {
      sendIpc("studio_preview_replace", {
        find: document.getElementById("frFind").value,
        use_regex: document.getElementById("frRegex").checked,
        case_sensitive: document.getElementById("frCase").checked,
        whole_word: document.getElementById("frWhole").checked,
        scope: document.getElementById("frScope").value,
      });
    };
    document.getElementById("btnStFindRepl").onclick = () => { openModal("findReplModal"); reqFrPreview(); };
    ["frFind", "frRegex", "frCase", "frWhole", "frScope"].forEach((id) => {
      const el = document.getElementById(id);
      if (el) { el.oninput = reqFrPreview; el.onchange = reqFrPreview; }
    });
    document.getElementById("btnFrApply").onclick = () => {
      sendIpc("studio_batch_replace_adv", {
        find: document.getElementById("frFind").value,
        replace: document.getElementById("frRepl").value,
        use_regex: document.getElementById("frRegex").checked,
        case_sensitive: document.getElementById("frCase").checked,
        whole_word: document.getElementById("frWhole").checked,
        scope: document.getElementById("frScope").value,
      });
      closeModal("findReplModal");
    };
    document.getElementById("btnStCatHub").onclick = () => { openModal("catHubModal"); renderCatHub("tm"); };
    document.querySelectorAll("[data-cat-tab]").forEach((b) => { b.onclick = () => renderCatHub(b.dataset.catTab); });
    document.getElementById("btnTmPre100").onclick = () => sendIpc("studio_tm_pretranslate", { min_pct: 100 });
    document.getElementById("btnTmPre85").onclick = () => sendIpc("studio_tm_pretranslate", { min_pct: 85 });
    document.getElementById("btnTmImport").onclick = () => sendIpc("studio_tm_import_tmx");
    document.getElementById("btnTmExport").onclick = () => sendIpc("studio_tm_export_tmx");
    document.getElementById("btnTmClear").onclick = () => sendIpc("studio_tm_clear");
    document.getElementById("btnTmConcRun").onclick = () => sendIpc("studio_tm_concordance", { query: document.getElementById("tmConcInput").value.trim() });
    document.getElementById("tmConcInput").onkeydown = (e) => { if (e.key === "Enter") sendIpc("studio_tm_concordance", { query: e.target.value.trim() }); };
    document.getElementById("btnGlAdd").onclick = () => {
      const src = document.getElementById("glSrcInp").value.trim();
      const tgt = document.getElementById("glTgtInp").value.trim();
      const note = document.getElementById("glNoteInp").value.trim();
      const dnt = document.getElementById("glDntChk").checked;
      if (!src) return;
      sendIpc("studio_glossary_upsert", { id: "", source: src, target: dnt ? src : tgt, note, case_sensitive: false, do_not_translate: dnt });
      document.getElementById("glSrcInp").value = "";
      document.getElementById("glTgtInp").value = "";
      document.getElementById("glNoteInp").value = "";
      setTimeout(() => renderCatHub("gl"), 120);
    };
    document.getElementById("btnGlImp").onclick = () => sendIpc("studio_glossary_import");
    document.querySelectorAll("[data-gl-exp]").forEach((b) => { b.onclick = () => sendIpc("studio_glossary_export", { format: b.dataset.glExp }); });
    document.getElementById("btnCatPseudo").onclick = () => sendIpc("studio_pseudo_localize", { scope: "untranslated" });
    document.querySelectorAll("[data-exp-fmt]").forEach((b) => { b.onclick = () => sendIpc("studio_export_texts", { format: b.dataset.expFmt }); });

    document.getElementById("btnStBoxPreview").onclick = () => openVwfPreview(stFocusedRowId);
    document.getElementById("vwfPresetSel").onchange = (e) => {
      const p = VWF_PRESETS[e.target.value];
      if (p) { document.getElementById("vwfWidthInp").value = p.w; document.getElementById("vwfLinesInp").value = p.lines; }
      renderVwfBox();
    };
    document.getElementById("vwfWidthInp").oninput = renderVwfBox;
    document.getElementById("vwfLinesInp").oninput = renderVwfBox;
    document.getElementById("vwfTrEdit").oninput = () => {
      renderVwfBox();
      if (vwfRowId) sendIpc("studio_edit_text", { id: vwfRowId, value: document.getElementById("vwfTrEdit").value });
    };
    document.getElementById("btnVwfAutoWrap").onclick = () => {
      const preset = VWF_PRESETS[document.getElementById("vwfPresetSel").value] || VWF_PRESETS.nes;
      const boxW = Math.max(80, Number(document.getElementById("vwfWidthInp").value) || preset.w);
      const raw = document.getElementById("vwfTrEdit").value || "";
      const wrappedPages = raw.split(/\[WAIT\]/g).map((pg) => {
        const words = pg.replace(/\s+/g, " ").trim().split(" ").filter(Boolean);
        const out = [];
        let cur = "";
        for (const w of words) {
          const cand = cur ? `${cur} ${w}` : w;
          if (measureVwfLinePx(cand, preset) <= boxW || !cur) cur = cand;
          else { out.push(cur); cur = w; }
        }
        if (cur) out.push(cur);
        return out.join("\n");
      });
      document.getElementById("vwfTrEdit").value = wrappedPages.join("\n[WAIT]\n");
      document.getElementById("vwfTrEdit").dispatchEvent(new Event("input"));
    };
    document.getElementById("btnStSanitize").onclick = () => sendIpc("studio_sanitize_texts");
    document.getElementById("btnStAutoTranslate").onclick = () => {
      const s = (appState && appState.settings) || {};
      const prov = s.translator_provider || "auto";
      const model = s.translator_model || "";
      document.getElementById("trEngineInfo").textContent = `${tr("tr_provider_label")}: ${prov.toUpperCase()}${model ? " (" + model + ")" : ""}`;
      document.getElementById("trSrcLang").value = s.translator_source_lang || "auto";
      document.getElementById("trTgtLang").value = s.translator_target_lang || "ru";
      syncAllStormSelects();
      openModal("translateModal");
    };
    document.querySelectorAll("[data-tr-scope]").forEach((b) => {
      b.onclick = () => {
        trScope = b.dataset.trScope;
        document.querySelectorAll("[data-tr-scope]").forEach((x) => x.classList.toggle("active", x === b));
      };
    });
    document.getElementById("btnTrOpenSettings").onclick = () => { closeModal("translateModal"); renderSettingsPickers(); openModal("settingsModal"); };
    document.getElementById("btnTrCancel").onclick = () => sendIpc("studio_translate_cancel");
    document.getElementById("btnTrStart").onclick = () => {
      const sp = appState && appState.studio_project;
      if (!sp) return;
      let ids = [];
      if (trScope === "page") ids = stLastDisplaySliceIds.slice();
      else if (trScope === "all") ids = (sp.texts || []).map((t) => t.id);
      else ids = (sp.texts || []).filter((t) => !t.translation.trim()).map((t) => t.id);
      if (!ids.length) return showToast("info", tr("st_empty"));
      sendIpc("studio_translate_texts", {
        ids,
        source_lang: document.getElementById("trSrcLang").value,
        target_lang: document.getElementById("trTgtLang").value,
      });
    };
    document.getElementById("btnStLoadTbl").onclick = () => sendIpc("studio_load_tbl");
    document.getElementById("btnStExportTxt").onclick = () => sendIpc("studio_export_texts");
    document.getElementById("btnStImportTxt").onclick = () => sendIpc("studio_import_texts");
    document.getElementById("stEncodingSelect").onchange = (e) => sendIpc("studio_reextract", { encoding: e.target.value });
    document.getElementById("btnStRelSearch").onclick = () => {
      document.getElementById("relSearchResults").innerHTML = "";
      openModal("relSearchModal");
      setTimeout(() => document.getElementById("relSearchInput").focus(), 20);
    };
    document.getElementById("btnRelRun").onclick = () => {
      const q = document.getElementById("relSearchInput").value.trim() || "AUTO";
      sendIpc("studio_relative_search", { query: q });
    };
    document.getElementById("btnRelAuto").onclick = () => {
      sendIpc("studio_relative_search", { query: "AUTO" });
    };
    document.getElementById("relSearchInput").onkeydown = (e) => {
      if (e.key === "Enter") {
        e.preventDefault();
        sendIpc("studio_relative_search", { query: e.target.value.trim() || "AUTO" });
      }
    };
    initStudioColumnResizers();

    // Canvas Texture Editor events
    const texCanvas = document.getElementById("texEdCanvas");
    const texCtx = texCanvas.getContext("2d");
    document.querySelectorAll("[data-ttool]").forEach((b) => {
      b.onclick = () => { texEdTool = b.dataset.ttool; document.querySelectorAll("[data-ttool]").forEach((x) => x.classList.toggle("active", x === b)); };
    });
    const rngSz = document.getElementById("texEdSize");
    if (rngSz) { syncRangeFill(rngSz); rngSz.addEventListener("input", () => syncRangeFill(rngSz)); }
    const rngOn = document.getElementById("texEdOnion");
    if (rngOn) { syncRangeFill(rngOn); rngOn.oninput = (e) => { syncRangeFill(e.target); document.getElementById("texEdOnionImg").style.opacity = String(Number(e.target.value) / 100); }; }
    document.getElementById("texEdZoomBtn").onclick = () => {
      const levels = [1, 2, 4, 6, 8, 12];
      const next = levels.find((l) => l > texEdZoom) || 1;
      texEdZoom = next;
      texCanvas.style.width = `${texCanvas.width * texEdZoom}px`;
      texCanvas.style.height = `${texCanvas.height * texEdZoom}px`;
      document.getElementById("texEdZoomBtn").textContent = `Zoom ${texEdZoom}x`;
      updateTexGridOverlay();
    };
    document.getElementById("texEdGridSel").onchange = (e) => { texEdGridSize = Number(e.target.value) || 0; updateTexGridOverlay(); };
    document.getElementById("texEdFlipH").onclick = () => {
      texEdUndoStack.push(texCtx.getImageData(0, 0, texCanvas.width, texCanvas.height));
      texEdRedoStack = [];
      const tmp = document.createElement("canvas"); tmp.width = texCanvas.width; tmp.height = texCanvas.height;
      const tctx = tmp.getContext("2d"); tctx.translate(tmp.width, 0); tctx.scale(-1, 1); tctx.drawImage(texCanvas, 0, 0);
      texCtx.clearRect(0, 0, texCanvas.width, texCanvas.height); texCtx.drawImage(tmp, 0, 0);
    };
    document.getElementById("texEdFlipV").onclick = () => {
      texEdUndoStack.push(texCtx.getImageData(0, 0, texCanvas.width, texCanvas.height));
      texEdRedoStack = [];
      const tmp = document.createElement("canvas"); tmp.width = texCanvas.width; tmp.height = texCanvas.height;
      const tctx = tmp.getContext("2d"); tctx.translate(0, tmp.height); tctx.scale(1, -1); tctx.drawImage(texCanvas, 0, 0);
      texCtx.clearRect(0, 0, texCanvas.width, texCanvas.height); texCtx.drawImage(tmp, 0, 0);
    };
    const canvasPoint = (e) => {
      const r = texCanvas.getBoundingClientRect();
      return { x: Math.floor((e.clientX - r.left) * (texCanvas.width / r.width)), y: Math.floor((e.clientY - r.top) * (texCanvas.height / r.height)) };
    };
    const paintAt = (pt) => {
      const sz = Number(document.getElementById("texEdSize").value) || 2;
      if (texEdTool === "eraser") { texCtx.clearRect(pt.x - Math.floor(sz / 2), pt.y - Math.floor(sz / 2), sz, sz); }
      else { texCtx.fillStyle = document.getElementById("texEdColor").value; texCtx.fillRect(pt.x - Math.floor(sz / 2), pt.y - Math.floor(sz / 2), sz, sz); }
    };
    texCanvas.addEventListener("mousedown", (e) => {
      const pt = canvasPoint(e);
      if (texEdTool === "picker") {
        const d = texCtx.getImageData(pt.x, pt.y, 1, 1).data;
        const hex = "#" + [d[0], d[1], d[2]].map((v) => v.toString(16).padStart(2, "0")).join("");
        document.getElementById("texEdColor").value = hex;
        return;
      }
      texEdUndoStack.push(texCtx.getImageData(0, 0, texCanvas.width, texCanvas.height));
      if (texEdUndoStack.length > 30) texEdUndoStack.shift();
      texEdRedoStack = [];
      if (texEdTool === "fill") {
        floodFillCanvas(texCtx, texCanvas.width, texCanvas.height, pt.x, pt.y, document.getElementById("texEdColor").value);
        return;
      }
      if (texEdTool === "line" || texEdTool === "rect") {
        texEdShapeStart = pt;
        texEdShapeSnap = texCtx.getImageData(0, 0, texCanvas.width, texCanvas.height);
        texEdDrawing = true;
        return;
      }
      if (texEdTool === "text") {
        const txt = document.getElementById("texEdTextInput").value;
        if (txt) {
          texCtx.font = `bold ${Math.max(8, Number(document.getElementById("texEdSize").value) * 3)}px Inter, sans-serif`;
          texCtx.fillStyle = document.getElementById("texEdColor").value;
          texCtx.fillText(txt, pt.x, pt.y);
        }
        return;
      }
      texEdDrawing = true; paintAt(pt);
    });
    texCanvas.addEventListener("mousemove", (e) => {
      if (!texEdDrawing) return;
      const pt = canvasPoint(e);
      if ((texEdTool === "line" || texEdTool === "rect") && texEdShapeStart && texEdShapeSnap) {
        texCtx.putImageData(texEdShapeSnap, 0, 0);
        const col = document.getElementById("texEdColor").value;
        const sz = Number(document.getElementById("texEdSize").value) || 1;
        if (texEdTool === "line") drawBresenhamLine(texCtx, texEdShapeStart.x, texEdShapeStart.y, pt.x, pt.y, col, sz);
        else {
          texCtx.strokeStyle = col; texCtx.lineWidth = sz;
          texCtx.strokeRect(Math.min(texEdShapeStart.x, pt.x) + 0.5, Math.min(texEdShapeStart.y, pt.y) + 0.5, Math.abs(pt.x - texEdShapeStart.x), Math.abs(pt.y - texEdShapeStart.y));
        }
      } else {
        paintAt(pt);
      }
    });
    window.addEventListener("mouseup", () => { texEdDrawing = false; texEdShapeStart = null; texEdShapeSnap = null; });
    document.getElementById("texEdUndoBtn").onclick = () => {
      const prev = texEdUndoStack.pop();
      if (prev) { texEdRedoStack.push(texCtx.getImageData(0, 0, texCanvas.width, texCanvas.height)); texCtx.putImageData(prev, 0, 0); }
    };
    document.getElementById("texEdRedoBtn").onclick = () => {
      const nxt = texEdRedoStack.pop();
      if (nxt) { texEdUndoStack.push(texCtx.getImageData(0, 0, texCanvas.width, texCanvas.height)); texCtx.putImageData(nxt, 0, 0); }
    };
    document.getElementById("texEdSaveBtn").onclick = () => {
      if (texEdId) { sendIpc("studio_save_texture_canvas", { id: texEdId, data_url: texCanvas.toDataURL("image/png") }); closeModal("texEditorModal"); }
    };

    // Screenshots & Issues
    document.querySelectorAll("#shotsTabFilterChips .filter-chip").forEach((b) => {
      b.onclick = () => {
        shotsTabFilter = b.dataset.shf;
        document.querySelectorAll("#shotsTabFilterChips .filter-chip").forEach((x) => x.classList.toggle("active", x === b));
        if (appState && appState.active_session) renderScreenshots(appState.active_session);
      };
    });
    document.getElementById("btnToggleAnnotPreview").onclick = () => {
      showOverlay = !showOverlay;
      document.getElementById("btnToggleAnnotPreview").textContent = showOverlay ? tr("toggle_overlay") : tr("toggle_overlay_off");
      if (appState && appState.active_session) renderScreenshots(appState.active_session);
    };
    document.getElementById("btnOpenContactSheet").onclick = () => {
      const url = appState && appState.active_session && appState.active_session.contact_sheet_url;
      if (!url) return showToast("warn", tr("empty_shots"));
      document.getElementById("sheetImg").src = url;
      openModal("sheetModal");
    };
    document.getElementById("btnSheetCopyModal").onclick = () => sendIpc("copy_contact_sheet");
    document.getElementById("issueSearch").oninput = (e) => { issueSearchText = e.target.value; if (appState && appState.active_session) renderIssues(appState.active_session); };
    document.querySelectorAll("#issueOriginChips .filter-chip").forEach((b) => {
      b.onclick = () => {
        issueOriginFilter = b.dataset.origin;
        document.querySelectorAll("#issueOriginChips .filter-chip").forEach((x) => x.classList.toggle("active", x === b));
        if (appState && appState.active_session) renderIssues(appState.active_session);
      };
    });
    document.querySelectorAll("[data-bulk]").forEach((b) => { b.onclick = () => sendIpc("select_issues_bulk", { mode: b.dataset.bulk }); });

    // Library, Rules, Console
    document.getElementById("libSearch").oninput = (e) => { libSearchText = e.target.value; renderLibrary(); };
    document.getElementById("btnRefreshLib").onclick = () => sendIpc("scan_library");
    const doRuleSearch = () => { const q = document.getElementById("rulesSearchInput").value.trim(); if (q) sendIpc("search_rules", { query: q }); };
    document.getElementById("btnRulesSearch").onclick = doRuleSearch;
    document.getElementById("rulesSearchInput").onkeydown = (e) => { if (e.key === "Enter") doRuleSearch(); };
    document.querySelectorAll("[data-rq]").forEach((b) => { b.onclick = () => { document.getElementById("rulesSearchInput").value = b.dataset.rq; doRuleSearch(); }; });
    document.getElementById("btnCopyLogs").onclick = () => {
      sendIpc("copy_text", { text: ((appState && appState.active_session && appState.active_session.logs) || []).map((l) => `[${l.ts}] ${l.text}`).join("\n") });
    };

    // Settings
    [["setLang", "language"], ["setScale", "scale"], ["setTargetLevel", "target_level"],
     ["setToolsDir", "tools_dir"], ["setTranslateRoot", "translate_root"], ["setPythonExe", "python_exe"], ["setAgyExe", "agy_exe"],
     ["setTrProvider", "translator_provider"], ["setTrModel", "translator_model"],
     ["setTrApiKey", "translator_api_key"], ["setTrEndpoint", "translator_endpoint"],
     ["setTrSrcLang", "translator_source_lang"], ["setTrTgtLang", "translator_target_lang"],
     ["setTrCustomPrompt", "translator_custom_prompt"]]
      .forEach(([id, key]) => { const el = document.getElementById(id); if (el) el.onchange = (e) => updateSettingsField({ [key]: e.target.value }); });
    document.getElementById("setAlwaysOnTop").onchange = (e) => updateSettingsField({ always_on_top: e.target.checked });
    document.getElementById("setTrGlossary").onchange = (e) => updateSettingsField({ translator_use_glossary: e.target.checked });
    document.getElementById("setTrBytes").onchange = (e) => updateSettingsField({ translator_respect_bytes: e.target.checked });
    document.getElementById("setTrUseTm").onchange = (e) => updateSettingsField({ translator_use_tm: e.target.checked });
    document.getElementById("btnTestTranslator").onclick = () => sendIpc("test_translator");

    // Lightbox & Annotation Modal
    document.querySelectorAll("[data-lb-mode]").forEach((b) => { b.onclick = () => { lbMode = b.dataset.lbMode; if (appState && appState.active_session) renderLightboxContent(appState.active_session); }; });
    document.getElementById("lbBtnCopyPng").onclick = () => { if (lbShotId) sendIpc("copy_single_screenshot", { id: lbShotId, mode: lbMode }); };
    document.getElementById("lbSaveNote").onclick = () => { if (lbShotId) sendIpc("update_screenshot_note", { id: lbShotId, note: document.getElementById("lbNoteInput").value }); };
    const lbDrawBtn = document.getElementById("lbBtnDraw"), lbStage = document.getElementById("lbStage"), lbImg = document.getElementById("lbImage"), lbRect = document.getElementById("lbDrawRect");
    lbDrawBtn.onclick = () => { lbDrawEnabled = !lbDrawEnabled; lbDrawBtn.classList.toggle("active", lbDrawEnabled); lbStage.classList.toggle("drawing", lbDrawEnabled); };
    lbStage.addEventListener("mousedown", (e) => {
      if (!lbDrawEnabled || e.button !== 0 || lbImg.classList.contains("hidden")) return;
      const sr = lbStage.getBoundingClientRect();
      drawStart = { x: e.clientX - sr.left, y: e.clientY - sr.top };
      drawBox = null;
      lbRect.classList.remove("hidden");
      lbRect.style.left = `${drawStart.x}px`; lbRect.style.top = `${drawStart.y}px`; lbRect.style.width = "0px"; lbRect.style.height = "0px";
    });
    lbStage.addEventListener("mousemove", (e) => {
      if (!drawStart) return;
      const sr = lbStage.getBoundingClientRect();
      const cx = e.clientX - sr.left, cy = e.clientY - sr.top;
      const x = Math.min(drawStart.x, cx), y = Math.min(drawStart.y, cy), w = Math.abs(cx - drawStart.x), h = Math.abs(cy - drawStart.y);
      lbRect.style.left = `${x}px`; lbRect.style.top = `${y}px`; lbRect.style.width = `${w}px`; lbRect.style.height = `${h}px`;
      drawBox = { x, y, w, h, stageRect: sr };
    });
    window.addEventListener("mouseup", () => {
      if (!drawStart) return;
      drawStart = null; lbRect.classList.add("hidden");
      if (!drawBox || drawBox.w < 8 || drawBox.h < 8 || !lbShotId) return;
      const ir = lbImg.getBoundingClientRect();
      const ax = Math.max(0, Math.round((drawBox.x + drawBox.stageRect.left - ir.left) * ((lbImg.naturalWidth || 1) / ir.width)));
      const ay = Math.max(0, Math.round((drawBox.y + drawBox.stageRect.top - ir.top) * ((lbImg.naturalHeight || 1) / ir.height)));
      const aw = Math.max(6, Math.round(drawBox.w * ((lbImg.naturalWidth || 1) / ir.width)));
      const ah = Math.max(6, Math.round(drawBox.h * ((lbImg.naturalHeight || 1) / ir.height)));
      pendingAnnotation = { screenshot_id: lbShotId, x: ax, y: ay, w: aw, h: ah };
      document.getElementById("annBboxMeta").textContent = `bbox: [${ax}, ${ay}, ${aw}x${ah}]`;
      document.getElementById("annCommentInput").value = "";
      openModal("annotationModal");
      setTimeout(() => document.getElementById("annCommentInput").focus(), 20);
      drawBox = null;
    });
    const submitAnn = () => {
      if (!pendingAnnotation) return;
      const c = document.getElementById("annCommentInput").value.trim();
      if (!c) return;
      sendIpc("add_manual_annotation", Object.assign({}, pendingAnnotation, { comment: c }));
      pendingAnnotation = null; closeModal("annotationModal");
    };
    document.getElementById("btnSaveAnnotation").onclick = submitAnn;
    document.getElementById("annCommentInput").onkeydown = (e) => { if (e.key === "Enter") { e.preventDefault(); submitAnn(); } };

    // Close modals on ESC + global Ctrl+Z / Ctrl+Y in Studio mode
    document.querySelectorAll("[data-close-modal]").forEach((b) => { b.onclick = () => closeModal(b.dataset.closeModal); });
    document.addEventListener("keydown", (e) => {
      if (e.key === "Escape") {
        if (activeDd) { closeActiveDropdown(); return; }
        const open = Array.from(document.querySelectorAll(".modal-backdrop:not(.hidden)"));
        if (open.length) open[open.length - 1].classList.add("hidden");
      } else if ((e.ctrlKey || e.metaKey) && appState && appState.settings.app_mode === "studio") {
        if (e.key.toLowerCase() === "h") { e.preventDefault(); openModal("findReplModal"); return; }
        const tag = (document.activeElement && document.activeElement.tagName || "").toLowerCase();
        if (tag === "input" || tag === "textarea") return;
        if (e.key.toLowerCase() === "z" && !e.shiftKey) { e.preventDefault(); sendIpc("studio_undo"); }
        else if (e.key.toLowerCase() === "y" || (e.key.toLowerCase() === "z" && e.shiftKey)) { e.preventDefault(); sendIpc("studio_redo"); }
      }
    });


    const btnSide = document.getElementById("btnToggleSidebar");
    if (btnSide) btnSide.onclick = () => {
      if (window.innerWidth <= 860) {
        setMobileDrawer(!mobileDrawerOpen);
      } else if (appState && appState.settings) {
        updateSettingsField({ sidebar_collapsed: !appState.settings.sidebar_collapsed });
      }
    };
    const scrim = document.getElementById("sidebarScrim");
    if (scrim) scrim.onclick = () => setMobileDrawer(false);
    const btnUpdPill = document.getElementById("btnUpdatePill");
    if (btnUpdPill) btnUpdPill.onclick = () => { if (activeUpdateInfo) openUpdateModal(activeUpdateInfo); };
    const btnChkUpd = document.getElementById("btnCheckUpdatesAbout");
    if (btnChkUpd) btnChkUpd.onclick = () => sendIpc("check_updates", { manual: true });
    const btnChkUpdSys = document.getElementById("btnSetCheckUpd");
    if (btnChkUpdSys) btnChkUpdSys.onclick = () => sendIpc("check_updates", { manual: true });
    const btnOpenDSys = document.getElementById("btnOpenDataDirSys");
    if (btnOpenDSys) btnOpenDSys.onclick = () => sendIpc("open_data_dir");
    const btnConfirmExit = document.getElementById("btnConfirmExit");
    if (btnConfirmExit) btnConfirmExit.onclick = () => sendIpc("window_exit_app");
    const btnUpdDl = document.getElementById("btnUpdDownload");
    if (btnUpdDl) btnUpdDl.onclick = () => {
      btnUpdDl.disabled = true;
      sendIpc("download_update", { mirror: selectedUpdateMirror });
    };
    const btnUpdSkip = document.getElementById("btnUpdSkip");
    if (btnUpdSkip) btnUpdSkip.onclick = () => {
      if (activeUpdateInfo && activeUpdateInfo.latest_version) {
        updateSettingsField({ skipped_update_version: activeUpdateInfo.latest_version });
      }
      closeModal("updateModal");
    };
    const btnUpdPage = document.getElementById("btnUpdOpenPage");
    if (btnUpdPage) btnUpdPage.onclick = () => {
      if (!activeUpdateInfo) return;
      const u = selectedUpdateMirror === "github"
        ? (activeUpdateInfo.github_release_url || activeUpdateInfo.release_url)
        : (activeUpdateInfo.sgw_release_url || activeUpdateInfo.release_url);
      if (u) sendIpc("open_url", { url: u });
    };
    document.querySelectorAll("[data-umir]").forEach((b) => {
      b.onclick = () => {
        selectedUpdateMirror = b.dataset.umir;
        renderUpdateModalMirror();
      };
    });
    document.querySelectorAll("[data-open-url]").forEach((b) => {
      b.onclick = () => sendIpc("open_url", { url: b.dataset.openUrl });
    });
    document.querySelectorAll("#settingsTabs .modal-tab-btn").forEach((btn) => {
      btn.onclick = () => {
        const target = btn.dataset.spane;
        document.querySelectorAll("#settingsTabs .modal-tab-btn").forEach((x) => x.classList.toggle("active", x === btn));
        document.querySelectorAll("#settingsModal .settings-pane").forEach((p) => p.classList.toggle("active", p.id === target));
        if (target === "spAbout") renderAboutTab();
      };
    });
    const ctEl = document.getElementById("setCloseToTray");
    if (ctEl) ctEl.onchange = (e) => updateSettingsField({ close_to_tray: e.target.checked });
    const auEl = document.getElementById("setAutoUpdates");
    if (auEl) auEl.onchange = (e) => updateSettingsField({ auto_check_updates: e.target.checked });
    const ecoBind = document.getElementById("setSyncEco");
    if (ecoBind) ecoBind.onchange = (e) => updateSettingsField({ sync_ecosystem_profile: e.target.checked });
    document.querySelectorAll("[data-browse-dir]").forEach((b) => {
      b.onclick = () => sendIpc("pick_settings_dir", { field: b.dataset.browseDir });
    });
    document.querySelectorAll("[data-browse-file]").forEach((b) => {
      b.onclick = () => sendIpc("pick_settings_file", { field: b.dataset.browseFile });
    });
    const btnRev = document.getElementById("btnRevealApiKey");
    if (btnRev) btnRev.onclick = () => {
      const inp = document.getElementById("setTrApiKey");
      if (inp) inp.type = inp.type === "password" ? "text" : "password";
    };
    const btnExpB = document.getElementById("btnExportBackup");
    if (btnExpB) btnExpB.onclick = () => sendIpc("export_settings_backup");
    const btnImpB = document.getElementById("btnImportBackup");
    if (btnImpB) btnImpB.onclick = () => sendIpc("import_settings_backup");
    const btnOpenD = document.getElementById("btnOpenDataDir");
    if (btnOpenD) btnOpenD.onclick = () => sendIpc("open_data_dir");

    // Interactive guide events are bound dynamically in renderGuideView().

    // Resizable settings modal handles
    const sCard = document.getElementById("settingsModalCard");
    if (sCard) {
      let rz = null;
      sCard.querySelectorAll("[data-resize]").forEach((h) => {
        h.addEventListener("pointerdown", (ev) => {
          ev.preventDefault();
          rz = { dir: h.dataset.resize, sx: ev.clientX, sy: ev.clientY, sw: sCard.offsetWidth, sh: sCard.offsetHeight };
          h.setPointerCapture(ev.pointerId);
        });
      });
      window.addEventListener("pointermove", (ev) => {
        if (!rz) return;
        const dx = ev.clientX - rz.sx, dy = ev.clientY - rz.sy;
        let nw = rz.sw, nh = rz.sh;
        if (rz.dir.includes("e")) nw = rz.sw + dx;
        if (rz.dir.includes("w")) nw = rz.sw - dx;
        if (rz.dir.includes("s")) nh = rz.sh + dy;
        if (rz.dir.includes("n")) nh = rz.sh - dy;
        nw = Math.max(680, Math.min(Math.round(window.innerWidth * 0.96), nw));
        nh = Math.max(480, Math.min(Math.round(window.innerHeight * 0.94), nh));
        sCard.style.width = `${nw}px`;
        sCard.style.height = `${nh}px`;
      });
      window.addEventListener("pointerup", () => {
        if (!rz) return;
        const nw = sCard.offsetWidth, nh = sCard.offsetHeight;
        rz = null;
        updateSettingsField({ settings_modal_w: nw, settings_modal_h: nh });
      });
    }

    // Click backdrop to close modals (Law 55)
    document.querySelectorAll(".modal-backdrop").forEach((bd) => {
      bd.addEventListener("pointerdown", (e) => {
        if (e.target === bd) bd.classList.add("hidden");
      });
    });

    // F1 opens guide, arrows navigate guide only when no modal/input is focused
    document.addEventListener("keydown", (e) => {
      const tag = (document.activeElement && document.activeElement.tagName || "").toUpperCase();
      const inInput = tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || (document.activeElement && document.activeElement.isContentEditable);
      const anyModalOpen = !!document.querySelector(".modal-backdrop:not(.hidden)");
      if (e.key === "F1") { e.preventDefault(); switchTab("guide"); }
      else if (activeTab === "guide" && !inInput && !anyModalOpen && e.key === "ArrowRight") {
        const ch = GUIDE_CHAPTERS[guideChapterIdx];
        guidePinIdx = (guidePinIdx + 1) % ch.pins.length;
        renderGuideView();
      }
      else if (activeTab === "guide" && !inInput && !anyModalOpen && e.key === "ArrowLeft") {
        const ch = GUIDE_CHAPTERS[guideChapterIdx];
        guidePinIdx = (guidePinIdx - 1 + ch.pins.length) % ch.pins.length;
        renderGuideView();
      }
    });

    syncAllStormSelects();
    sendIpc("ready");
  });
})();
