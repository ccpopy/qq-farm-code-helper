const { invoke } = window.__TAURI__.core
const { listen } = window.__TAURI__.event

const elements = {
  accountName: document.querySelector('#accountName'),
  accountsCard: document.querySelector('#accountsCard'),
  accountsHeadingText: document.querySelector('#accountsHeadingText'),
  accountsNote: document.querySelector('#accountsNote'),
  brandSubtitle: document.querySelector('#brandSubtitle'),
  confirmSync: document.querySelector('#confirmSync'),
  confirmSyncButton: document.querySelector('#confirmSyncButton'),
  confirmSyncDetail: document.querySelector('#confirmSyncDetail'),
  copyOnlyButton: document.querySelector('#copyOnlyButton'),
  autoSync: document.querySelector('#autoSync'),
  captureCard: document.querySelector('#captureCard'),
  captureDirectory: document.querySelector('#captureDirectory'),
  captureEmpty: document.querySelector('#captureEmpty'),
  captureState: document.querySelector('#captureState'),
  captureStats: document.querySelector('#captureStats'),
  captureDirectoryPath: document.querySelector('#captureDirectoryPath'),
  copyCaptureDirectoryButton: document.querySelector('#copyCaptureDirectoryButton'),
  cleanupButton: document.querySelector('#cleanupButton'),
  checkUpdateButton: document.querySelector('#checkUpdateButton'),
  detectQqButton: document.querySelector('#detectQqButton'),
  inlineMessage: document.querySelector('#inlineMessage'),
  installUpdateButton: document.querySelector('#installUpdateButton'),
  manualAccount: document.querySelector('#manualAccount'),
  manualQqNumber: document.querySelector('#manualQqNumber'),
  openCaptureDirectoryButton: document.querySelector('#openCaptureDirectoryButton'),
  plotEmpty: document.querySelector('#plotEmpty'),
  plotEmptyDetail: document.querySelector('#plotEmptyDetail'),
  plotEmptyTitle: document.querySelector('#plotEmptyTitle'),
  plotList: document.querySelector('#plotList'),
  protocolCapture: document.querySelector('#protocolCapture'),
  protocolField: document.querySelector('#protocolField'),
  proxyPort: document.querySelector('#proxyPort'),
  saveButton: document.querySelector('#saveButton'),
  serverToken: document.querySelector('#serverToken'),
  serverUrl: document.querySelector('#serverUrl'),
  sessionCard: document.querySelector('#sessionCard'),
  sessionTally: document.querySelector('#sessionTally'),
  settingsForm: document.querySelector('#settingsForm'),
  settingsCard: document.querySelector('#settingsCard'),
  startButton: document.querySelector('#startButton'),
  startButtonText: document.querySelector('#startButtonText'),
  statusBadge: document.querySelector('#statusBadge'),
  statusDetail: document.querySelector('#statusDetail'),
  statusSignal: document.querySelector('#statusSignal'),
  statusTitle: document.querySelector('#statusTitle'),
  stopButton: document.querySelector('#stopButton'),
  systemProxyButton: document.querySelector('#systemProxyButton'),
  syncOfficialFriends: document.querySelector('#syncOfficialFriends'),
  tabQq: document.querySelector('#tabQq'),
  tabQqCount: document.querySelector('#tabQqCount'),
  tabWx: document.querySelector('#tabWx'),
  tabWxCount: document.querySelector('#tabWxCount'),
  testButton: document.querySelector('#testButton'),
  toggleToken: document.querySelector('#toggleToken'),
  useManualQqButton: document.querySelector('#useManualQqButton'),
  toastViewport: document.querySelector('#toastViewport'),
  updateBar: document.querySelector('#updateBar'),
  updateNotes: document.querySelector('#updateNotes'),
  updateProxy: document.querySelector('#updateProxy'),
  updateProxyUrl: document.querySelector('#updateProxyUrl'),
  updateStatus: document.querySelector('#updateStatus'),
  updateTarget: document.querySelector('#updateTarget'),
  versionChip: document.querySelector('#versionChip'),
  wechatBar: document.querySelector('#wechatBar'),
  wechatDot: document.querySelector('#wechatDot'),
  wechatNewButton: document.querySelector('#wechatNewButton'),
  wechatNewForm: document.querySelector('#wechatNewForm'),
  wechatNewName: document.querySelector('#wechatNewName'),
  wechatStatusText: document.querySelector('#wechatStatusText'),
}

const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)')
const identityPollInterval = 2000
const protocolUnlockTarget = 5

let identityMode = 'detect'
let activePlatform = 'qq'
let pendingConfirmQq = ''
let currentPhase = 'idle'
let currentCaptureDirectory = ''
// 当前或最近一次协议抓包会话：{ directory, startedAt, endedAt, observedLive, live, summary }
let captureSession = null
let captureTicker = 0
let captureStatsPending = false
let currentSession = {
  active: false,
  protocolMode: false,
  proxyPort: null,
  windowsSystemProxy: false,
  armedQq: null,
  armedPlatform: null,
  target: null,
  targetPlatform: null,
  detail: '',
}
let currentIdentityCandidates = []
let currentIdentityError = ''
let consecutiveIdentityFailures = 0
let hasIdentityResult = false
let identityRequest = null
let wechatAccounts = []
let wechatLocalStatus = { running: false, miniProgramRunning: false, processName: '' }
let wechatServerConfigured = false
let wechatServerError = ''
let hasWeChatResult = false
let wechatRequest = null
let wechatPendingNewName = ''
let latestUpdate = null
let updateDownloadInProgress = false
let updateProxySaveQueue = Promise.resolve()
let preferredQqNumber = ''
let pendingSyncTarget = null
let modeSwitchPending = false
let protocolModeUnlocked = false
let protocolUnlockClicks = 0
let savedProtocolCapture = false
let startPending = false
let stopPending = false
let toastSequence = 0
// 本次运行中每个账号（QQ 号或 wx:<id>）的最近结果；停止代理后仍保留，方便对照哪些账号还没同步。
const accountResults = new Map()
// 正在后台捕获或向服务器同步的账号（可与下一个待命账号并发推进）。
const accountSyncStates = new Map()
// 每个账号保留自己尚未清除的可复制 Code，切号不会互相覆盖。
const codeQqNumbers = new Set()

const toastIcons = {
  success: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="m5 12 4 4L19 6"/></svg>',
  warning: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3 2.8 19h18.4L12 3Z"/><path d="M12 9v4"/><path d="M12 17h.01"/></svg>',
  error: '<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="m9 9 6 6"/><path d="m15 9-6 6"/></svg>',
  info: '<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 11v5"/><path d="M12 8h.01"/></svg>',
}
const toastDurations = { success: 4200, info: 5200, warning: 8000, error: 9000 }
const activeToasts = new Map()

function setupScrollArea() {
  const area = document.querySelector('#scrollArea')
  const viewport = document.querySelector('#scrollViewport')
  const bar = document.querySelector('#scrollBar')
  const thumb = document.querySelector('#scrollThumb')
  const banner = document.querySelector('#appBanner')
  const minThumbHeight = 28
  let idleTimer = 0
  let grabOffset = 0

  const trackHeight = () => bar.clientHeight - 2
  const overflow = () => viewport.scrollHeight - viewport.clientHeight

  function sync() {
    const distance = overflow()
    area.classList.toggle('scrollable', distance > 1)
    banner.classList.toggle('raised', viewport.scrollTop > 2)
    if (distance <= 1)
      return
    const height = Math.max(minThumbHeight, Math.round(trackHeight() * viewport.clientHeight / viewport.scrollHeight))
    thumb.style.height = `${height}px`
    thumb.style.transform = `translateY(${Math.round((trackHeight() - height) * viewport.scrollTop / distance)}px)`
  }

  function scrollToRatio(ratio) {
    viewport.scrollTop = Math.min(Math.max(ratio, 0), 1) * overflow()
  }

  viewport.addEventListener('scroll', () => {
    sync()
    area.classList.add('scrolling')
    clearTimeout(idleTimer)
    idleTimer = setTimeout(() => area.classList.remove('scrolling'), 700)
  }, { passive: true })

  thumb.addEventListener('pointerdown', (event) => {
    event.preventDefault()
    thumb.setPointerCapture(event.pointerId)
    grabOffset = event.clientY - thumb.getBoundingClientRect().top
    area.classList.add('dragging')
  })
  thumb.addEventListener('pointermove', (event) => {
    if (!area.classList.contains('dragging'))
      return
    scrollToRatio((event.clientY - grabOffset - bar.getBoundingClientRect().top - 1) / (trackHeight() - thumb.offsetHeight))
  })
  thumb.addEventListener('lostpointercapture', () => area.classList.remove('dragging'))

  bar.addEventListener('pointerdown', (event) => {
    if (event.target === thumb)
      return
    const page = viewport.clientHeight * 0.9
    viewport.scrollBy({
      top: event.clientY < thumb.getBoundingClientRect().top ? -page : page,
      behavior: reducedMotion.matches ? 'auto' : 'smooth',
    })
  })

  const observer = new ResizeObserver(sync)
  observer.observe(viewport)
  observer.observe(viewport.firstElementChild)
  sync()

  return {
    reset() {
      viewport.scrollTop = 0
      sync()
    },
  }
}

const scrollArea = setupScrollArea()

function isProtocolMode() {
  return protocolModeUnlocked && elements.protocolCapture.checked
}

function settingsPayload() {
  return {
    settings: {
      server_url: elements.serverUrl.value.trim(),
      account_name: elements.accountName.value.trim(),
      qq_number: preferredQqNumber,
      auto_sync: elements.autoSync.checked,
      sync_official_friends: elements.syncOfficialFriends.checked,
      proxy_port: Number(elements.proxyPort.value),
      protocol_capture: isProtocolMode(),
      update_proxy: elements.updateProxy.checked,
      update_proxy_url: elements.updateProxyUrl.value.trim(),
    },
    token: elements.serverToken.value.trim() || null,
  }
}

function setBusy(button, busy, busyText) {
  if (!button.dataset.originalText)
    button.dataset.originalText = button.textContent
  button.disabled = busy
  button.textContent = busy ? busyText : button.dataset.originalText
}

function toastDefaultTitle(type) {
  return {
    success: '操作成功',
    warning: '需要注意',
    error: '操作未完成',
    info: '状态提示',
  }[type] || '状态提示'
}

function dismissToast(id) {
  const entry = activeToasts.get(id)
  if (!entry || entry.closing)
    return
  entry.closing = true
  window.clearTimeout(entry.timer)
  entry.node.classList.remove('visible')
  entry.node.classList.add('leaving')
  activeToasts.delete(id)
  window.setTimeout(() => entry.node.remove(), 220)
}

function scheduleToast(entry, duration) {
  window.clearTimeout(entry.timer)
  if (duration > 0)
    entry.timer = window.setTimeout(() => dismissToast(entry.id), duration)
}

function showToast(message, { type = 'info', title, duration, id } = {}) {
  if (!message)
    return null
  if (!toastIcons[type])
    type = 'info'
  const toastId = id || `toast-${++toastSequence}`
  const timeout = duration ?? toastDurations[type]
  const existing = activeToasts.get(toastId)
  if (existing) {
    existing.node.dataset.type = type
    existing.node.setAttribute('role', type === 'error' || type === 'warning' ? 'alert' : 'status')
    existing.icon.innerHTML = toastIcons[type]
    existing.title.textContent = title || toastDefaultTitle(type)
    existing.message.textContent = message
    existing.node.classList.remove('refreshing')
    void existing.node.offsetWidth
    existing.node.classList.add('refreshing')
    scheduleToast(existing, timeout)
    return toastId
  }

  if (activeToasts.size >= 3)
    dismissToast(activeToasts.keys().next().value)

  const toast = document.createElement('article')
  toast.className = 'app-toast'
  toast.dataset.type = type
  toast.setAttribute('role', type === 'error' || type === 'warning' ? 'alert' : 'status')

  const icon = document.createElement('span')
  icon.className = 'toast-icon'
  icon.innerHTML = toastIcons[type]

  const copy = document.createElement('div')
  copy.className = 'toast-copy'
  const titleElement = document.createElement('strong')
  titleElement.textContent = title || toastDefaultTitle(type)
  const messageElement = document.createElement('p')
  messageElement.textContent = message
  copy.append(titleElement, messageElement)

  const closeButton = document.createElement('button')
  closeButton.className = 'toast-close'
  closeButton.type = 'button'
  closeButton.setAttribute('aria-label', '关闭提示')
  closeButton.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="m7 7 10 10"/><path d="m17 7-10 10"/></svg>'
  closeButton.addEventListener('click', () => dismissToast(toastId))

  toast.append(icon, copy, closeButton)
  elements.toastViewport.append(toast)
  const entry = {
    closing: false,
    icon,
    id: toastId,
    message: messageElement,
    node: toast,
    timer: 0,
    title: titleElement,
  }
  activeToasts.set(toastId, entry)
  toast.addEventListener('mouseenter', () => window.clearTimeout(entry.timer))
  toast.addEventListener('mouseleave', () => scheduleToast(entry, Math.min(timeout, 2400)))
  window.requestAnimationFrame(() => toast.classList.add('visible'))
  scheduleToast(entry, timeout)
  return toastId
}

function showMessage(message, { type = 'success', title, toast = true, duration, id } = {}) {
  elements.inlineMessage.textContent = message || ''
  elements.inlineMessage.classList.toggle('error', type === 'error')
  elements.inlineMessage.classList.toggle('warning', type === 'warning')
  if (message && toast)
    showToast(message, { type, title, duration, id })
}

function isManualIdentity() {
  return identityMode === 'manual'
}

function isWeChatPlatformKey(targetKey) {
  return String(targetKey || '').startsWith('wx:')
}

function targetPlatformForKey(targetKey, explicitPlatform) {
  if (explicitPlatform)
    return explicitPlatform
  return isWeChatPlatformKey(targetKey) ? 'wx' : 'qq'
}

function platformHasLiveActivity(platform) {
  const matches = key => targetPlatformForKey(key) === platform
  if (pendingSyncTarget && matches(pendingSyncTarget))
    return true
  if (currentSession.active && !currentSession.protocolMode && currentSession.armedQq) {
    const armedPlatform = currentSession.armedPlatform || targetPlatformForKey(currentSession.armedQq)
    if (armedPlatform === platform)
      return true
  }
  for (const key of accountSyncStates.keys()) {
    if (matches(key))
      return true
  }
  return false
}

function syncPlatformTabs() {
  const qqActive = activePlatform === 'qq'
  const wxActive = activePlatform === 'wx'
  elements.tabQq.classList.toggle('active', qqActive)
  elements.tabQq.setAttribute('aria-selected', String(qqActive))
  elements.tabWx.classList.toggle('active', wxActive)
  elements.tabWx.setAttribute('aria-selected', String(wxActive))
  elements.tabQq.classList.toggle('has-activity', !qqActive && platformHasLiveActivity('qq'))
  elements.tabWx.classList.toggle('has-activity', !wxActive && platformHasLiveActivity('wx'))
}

function applyPlatformCopy() {
  const manual = isManualIdentity()
  const isWx = activePlatform === 'wx'
  elements.brandSubtitle.textContent = isWx
    ? '从本机微信小游戏获取农场登录 Code'
    : (manual ? '从 Mac QQ 获取农场登录 Code' : '从 Windows QQ 获取农场登录 Code')
  elements.accountsHeadingText.textContent = isWx ? '微信账号' : '本机账号'
  elements.detectQqButton.title = isWx
    ? '刷新微信状态与服务器账号'
    : (manual ? '刷新已用账号' : '重新检测 Windows QQ')
  elements.detectQqButton.setAttribute('aria-label', elements.detectQqButton.title)
  elements.plotList.setAttribute('aria-label', isWx ? '微信农场账号' : (manual ? '本机 QQ 账号' : 'Windows QQ 账号'))
  elements.accountName.placeholder = manual ? 'macOS QQ' : 'Windows QQ'
  elements.manualAccount.classList.toggle('hidden', isWx || !manual)
  elements.wechatBar.classList.toggle('hidden', !isWx)
  elements.wechatNewForm.classList.toggle('hidden', !isWx)
  const note = (!isWx && manual) ? '使用 Surge 时请先取消 Set as System Proxy。' : ''
  elements.accountsNote.textContent = note
  elements.accountsNote.classList.toggle('hidden', !note)
  syncPlatformTabs()
}

function switchPlatform(platform) {
  const next = platform === 'wx' ? 'wx' : 'qq'
  if (activePlatform === next)
    return
  activePlatform = next
  applyPlatformCopy()
  renderAccounts()
  syncTaskUi()
  if (next === 'wx')
    void loadWeChatAccounts({ notify: false })
  else
    void detectLocalQq({ notify: false })
}

function fillSettings(data) {
  elements.serverUrl.value = data.settings.server_url || ''
  elements.accountName.value = data.settings.account_name || (isManualIdentity() ? 'macOS QQ' : 'Windows QQ')
  preferredQqNumber = data.settings.qq_number || ''
  elements.autoSync.checked = data.settings.auto_sync !== false
  elements.syncOfficialFriends.checked = data.settings.sync_official_friends !== false
  elements.proxyPort.value = data.settings.proxy_port || 8899
  savedProtocolCapture = data.settings.protocol_capture === true
  elements.protocolCapture.checked = protocolModeUnlocked && savedProtocolCapture
  elements.updateProxy.checked = data.settings.update_proxy !== false
  elements.updateProxyUrl.value = data.settings.update_proxy_url || 'https://ghproxy.net/'
  elements.serverToken.placeholder = data.token_configured ? '已保存，留空则保持不变' : '输入后台登录 Token'
  syncDeveloperControls()
  syncUpdateProxyState()
  syncTaskUi()
}

function syncDeveloperControls() {
  elements.protocolField.classList.toggle('hidden', !protocolModeUnlocked)
  elements.versionChip.classList.toggle('developer-unlocked', protocolModeUnlocked)
  elements.versionChip.setAttribute('aria-pressed', String(protocolModeUnlocked))
}

function handleVersionChipClick() {
  if (protocolModeUnlocked)
    return

  protocolUnlockClicks += 1
  const remaining = protocolUnlockTarget - protocolUnlockClicks
  if (remaining > 0) {
    showToast(`再点击 ${remaining} 次显示协议模式`, {
      type: 'info',
      title: '开发者设置',
      duration: 2600,
      id: 'protocol-unlock',
    })
    return
  }

  protocolModeUnlocked = true
  if (currentSession.active)
    savedProtocolCapture = currentSession.protocolMode
  elements.protocolCapture.checked = savedProtocolCapture
  syncDeveloperControls()
  syncTaskUi()
  renderAccounts()
  showToast('协议模式已显示', {
    type: 'success',
    title: '开发者设置',
    duration: 4200,
    id: 'protocol-unlock',
  })
}

function syncModePresentation() {
  const protocolMode = isProtocolMode()
  const port = currentSession.active && currentSession.proxyPort
    ? currentSession.proxyPort
    : (elements.proxyPort.value || 8899)
  elements.settingsCard.classList.toggle('protocol-enabled', protocolMode)
  elements.sessionCard.classList.toggle('protocol-enabled', protocolMode)
  elements.protocolField.classList.toggle('active', protocolMode)
  elements.startButton.classList.toggle('hidden', currentSession.active)
  elements.stopButton.classList.toggle('hidden', !currentSession.active)
  elements.systemProxyButton.classList.toggle('hidden', isManualIdentity() || currentSession.windowsSystemProxy)
  if (!currentSession.active && currentPhase !== 'preparing_proxy')
    renderEndpoint(`127.0.0.1:${port}`)
}

// 监听地址拆成主机与端口两段，端口是用户可改的部分，单独高亮。
function renderEndpoint(address) {
  const text = String(address || '')
  const split = text.lastIndexOf(':')
  const host = document.createElement('span')
  host.className = 'endpoint-host'
  host.textContent = split > 0 ? text.slice(0, split) : text
  const port = document.createElement('span')
  port.className = 'endpoint-port'
  port.textContent = split > 0 ? text.slice(split) : ''
  elements.statusTitle.replaceChildren(host, port)
}

function syncTaskUi() {
  const starting = startPending || currentPhase === 'preparing_proxy'
  const sessionActive = currentSession.active || starting
  const protocolMode = isProtocolMode()
  for (const element of [
    elements.accountName,
    elements.autoSync,
    elements.serverToken,
    elements.serverUrl,
    elements.testButton,
    elements.toggleToken,
  ])
    element.disabled = starting || stopPending || protocolMode
  elements.syncOfficialFriends.disabled = starting || stopPending || protocolMode || !elements.autoSync.checked
  elements.protocolCapture.disabled = starting || stopPending || modeSwitchPending
  elements.proxyPort.disabled = sessionActive || stopPending
  elements.proxyPort.title = sessionActive ? '代理运行期间端口固定，停止后可修改' : ''
  elements.saveButton.disabled = starting || stopPending || modeSwitchPending
  elements.startButton.disabled = sessionActive || stopPending || modeSwitchPending
  elements.startButtonText.textContent = starting
    ? '正在启动…'
    : (protocolMode ? '启动监听' : '启动代理')
  elements.stopButton.disabled = !currentSession.active || starting || stopPending || modeSwitchPending
  elements.cleanupButton.disabled = starting || stopPending || modeSwitchPending
  elements.systemProxyButton.disabled = starting || stopPending || modeSwitchPending || currentSession.windowsSystemProxy
  syncWeChatFormState()
  syncModePresentation()
}

function syncWeChatFormState() {
  const disabled = accountBusy() || isProtocolMode() || stopPending
  elements.wechatNewName.disabled = disabled
  elements.wechatNewButton.disabled = disabled
  elements.wechatNewButton.textContent = elements.autoSync.checked ? '新增并同步' : '获取新号 Code'
}

function syncUpdateProxyState() {
  elements.updateProxy.disabled = updateDownloadInProgress
  elements.updateProxyUrl.disabled = updateDownloadInProgress || !elements.updateProxy.checked
}

async function persistUpdateProxyPreference() {
  const enabled = elements.updateProxy.checked
  const proxyUrl = elements.updateProxyUrl.value
  const request = updateProxySaveQueue.catch(() => {}).then(() => invoke('save_update_proxy', { enabled, proxyUrl }))
  updateProxySaveQueue = request
  const normalized = await request
  if (elements.updateProxyUrl.value === proxyUrl)
    elements.updateProxyUrl.value = normalized
  return { useProxy: enabled, proxyUrl: normalized }
}

async function saveUpdateProxyPreference() {
  syncUpdateProxyState()
  try {
    await persistUpdateProxyPreference()
    elements.updateProxyUrl.removeAttribute('aria-invalid')
  }
  catch (error) {
    elements.updateProxyUrl.setAttribute('aria-invalid', 'true')
    showToast(String(error), { type: 'warning', title: '更新下载设置未保存', id: 'update-proxy-setting' })
  }
}

function formatBytes(bytes) {
  if (!Number.isFinite(bytes) || bytes <= 0)
    return '未知大小'
  if (bytes >= 1024 * 1024)
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
  return `${Math.ceil(bytes / 1024)} KB`
}

function releaseNotesSummary(notes) {
  return String(notes || '')
    .split(/\r?\n/)
    .map(line => line.replace(/^#{1,6}\s*/, '').replace(/^[-*]\s*/, '').replaceAll('`', '').trim())
    .filter(Boolean)
    .slice(0, 3)
    .join(' · ')
}

function setUpdateTarget(text) {
  const value = String(text || '').trim()
  elements.updateTarget.textContent = value
  elements.updateTarget.classList.toggle('hidden', !value)
}

function renderUpdate(info) {
  latestUpdate = info
  const currentVersion = `v${info.currentVersion}`
  const latestVersion = `v${info.latestVersion}`
  elements.versionChip.textContent = currentVersion
  elements.updateBar.classList.toggle('available', info.updateAvailable)
  elements.installUpdateButton.classList.toggle('hidden', !info.updateAvailable)

  if (info.updateAvailable) {
    elements.updateStatus.textContent = `可更新到 ${latestVersion} · ${formatBytes(info.packageSize)}`
    if (info.installMode === 'browser') {
      elements.installUpdateButton.textContent = '打开下载页'
      setUpdateTarget('')
    }
    else {
      elements.installUpdateButton.textContent = '下载并安装'
      setUpdateTarget(info.installTarget || '')
    }
    const summary = releaseNotesSummary(info.releaseNotes)
    elements.updateNotes.textContent = summary
    elements.updateNotes.classList.toggle('hidden', !summary)
  }
  else {
    elements.updateStatus.textContent = '已是最新版'
    setUpdateTarget('')
    elements.updateNotes.textContent = ''
    elements.updateNotes.classList.add('hidden')
  }
}

async function checkForUpdate({ silent = false } = {}) {
  setBusy(elements.checkUpdateButton, true, '检查中…')
  elements.updateStatus.textContent = '正在检查更新…'
  setUpdateTarget('')
  try {
    const info = await invoke('check_for_update')
    renderUpdate(info)
    if (info.updateAvailable) {
      showToast(`发现 v${info.latestVersion}，${info.installMode === 'browser' ? '可打开 GitHub 下载页。' : '点击“下载并安装”即可更新。'}`, {
        type: 'info',
        title: '发现新版本',
        duration: 8000,
        id: 'app-update',
      })
    }
    else if (!silent) {
      showToast(`当前已是最新版 v${info.currentVersion}。`, { type: 'success', title: '检查完成', id: 'app-update' })
    }
    return info
  }
  catch (error) {
    elements.updateStatus.textContent = '检查更新失败'
    setUpdateTarget(String(error))
    if (!silent)
      showMessage(String(error), { type: 'error', title: '检查更新失败' })
    return null
  }
  finally {
    setBusy(elements.checkUpdateButton, false)
  }
}

async function installUpdate() {
  if (updateDownloadInProgress)
    return
  if (!latestUpdate?.updateAvailable) {
    const info = await checkForUpdate()
    if (!info?.updateAvailable)
      return
  }

  const openReleasePage = latestUpdate?.installMode === 'browser'
  setBusy(elements.installUpdateButton, true, openReleasePage ? '打开中…' : '下载中…')
  updateDownloadInProgress = true
  syncUpdateProxyState()
  elements.checkUpdateButton.disabled = true
  elements.updateStatus.textContent = openReleasePage ? '正在打开下载页…' : '正在下载并校验更新包…'
  setUpdateTarget('')
  try {
    const preference = await persistUpdateProxyPreference()
    await invoke('install_update', preference)
    elements.updateStatus.textContent = openReleasePage ? '已打开下载页' : '校验完成，正在退出并安装…'
    if (openReleasePage) {
      setBusy(elements.installUpdateButton, false)
      updateDownloadInProgress = false
      syncUpdateProxyState()
      elements.checkUpdateButton.disabled = false
    }
  }
  catch (error) {
    showMessage(String(error), { type: 'error', title: '自动更新失败', duration: 10000 })
    elements.updateStatus.textContent = '更新失败，当前版本不变'
    setUpdateTarget(String(error))
    setBusy(elements.installUpdateButton, false)
    updateDownloadInProgress = false
    syncUpdateProxyState()
    elements.checkUpdateButton.disabled = false
  }
}

const plotGlyphs = {
  seed: '<svg viewBox="0 0 20 20" aria-hidden="true"><ellipse cx="10" cy="11" rx="3.6" ry="4.6"/></svg>',
  sprout: '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M10 17V9"/><path d="M10 12c-3.4 0-5.4-2-5.8-5 3.2-.3 5.3 1 5.8 3.8"/><path d="M10 10c.4-3 2.6-4.6 5.8-4.2-.1 3-2.2 5-5.8 5"/></svg>',
  ripe: '<svg viewBox="0 0 20 20" aria-hidden="true"><path class="fill" d="M10 16c-4.2 0-6.4-3-6-7.6C8.6 8 11 10 10 16Z"/><path class="fill" d="M10 16c-.6-5.4 2-8.6 6-8.2.4 4.8-2 8.2-6 8.2Z"/><path d="M10 18v-2"/></svg>',
  wilted: '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M10 17V8"/><path d="M10 8c-1-2.6-3.4-3.6-6-2.8.8 2.8 3 4.2 6 3.4"/><path d="M10 11c2.8.2 4.6 1.8 4.8 4.6-2.8.3-4.6-1.2-4.8-4.2"/></svg>',
}

function formatClock(date) {
  return date.toLocaleTimeString('zh-CN', { hour: '2-digit', minute: '2-digit' })
}

function detailLines(text) {
  return String(text || '').split(/\r?\n/).map(line => line.trim()).filter(Boolean)
}

function wechatIdentityFromProfile(profile) {
  if (!profile)
    return null
  return {
    accountId: profile.accountId,
    nickname: profile.accountName || profile.nickname || `微信账号 #${profile.accountId}`,
    avatarUrl: profile.avatarUrl || '',
    gid: profile.gid || '',
    openId: profile.openId || '',
  }
}

function wechatAccountByTargetKey(targetKey) {
  if (!isWeChatPlatformKey(targetKey) || targetKey === 'wx:new')
    return null
  const accountId = targetKey.slice(3)
  return wechatAccounts.find(account => account.accountId === accountId) || null
}

function identityByTarget(targetKey, explicitPlatform) {
  const platform = targetPlatformForKey(targetKey, explicitPlatform)
  if (platform === 'wx') {
    const account = wechatAccountByTargetKey(targetKey)
    if (account)
      return wechatIdentityFromProfile(account)
    if (targetKey === 'wx:new' && wechatPendingNewName)
      return { nickname: wechatPendingNewName, avatarUrl: '' }
    return null
  }
  return identityByQqNumber(targetKey)
}

function rememberAccountResult(status) {
  const targetKey = status.target_qq
  if (!targetKey)
    return
  const platform = targetPlatformForKey(targetKey, status.target_platform)
  const lines = detailLines(status.detail)
  const identity = identityByTarget(targetKey, platform) || accountResults.get(targetKey)?.identity
  if (status.phase === 'completed') {
    const profile = status.profile
    const summary = []
    if (profile?.gid)
      summary.push(`GID ${profile.gid}`)
    summary.push(...lines.filter(line => line.includes('好友')))
    const entry = {
      state: profile ? 'success' : 'captured',
      label: profile ? '已同步' : 'Code 可复制',
      detail: summary.join(' · ') || lines[0] || '',
      at: new Date(),
      identity,
    }
    if (platform === 'wx' && profile?.accountId) {
      const syncedKey = `wx:${profile.accountId}`
      accountResults.set(syncedKey, {
        ...entry,
        identity: wechatIdentityFromProfile(profile) || identity,
      })
      if (targetKey === 'wx:new') {
        accountResults.delete('wx:new')
        codeQqNumbers.delete('wx:new')
        elements.wechatNewName.value = ''
        wechatPendingNewName = ''
      }
      void loadWeChatAccounts({ notify: false })
    }
    else {
      accountResults.set(targetKey, entry)
      if (platform === 'qq')
        preferredQqNumber = targetKey
    }
  }
  else if (status.phase === 'error' || status.phase === 'identity_changed') {
    accountResults.set(targetKey, {
      state: 'failed',
      label: status.phase === 'identity_changed' ? '未同步' : '同步失败',
      detail: lines.filter(line => line !== 'Code 可复制').join(' · '),
      at: new Date(),
      identity,
    })
  }
}

function liveAccountState(targetKey) {
  const isWx = isWeChatPlatformKey(targetKey)
  const openPrompt = isWx ? '在微信里打开「QQ经典农场」小程序' : '在这个 QQ 里打开农场'
  if (pendingSyncTarget === targetKey && !currentSession.active) {
    return {
      state: 'working',
      label: '正在启动',
      detail: '正在安装临时证书，请在弹窗中确认',
    }
  }
  if (currentSession.active && !currentSession.protocolMode && currentSession.armedQq === targetKey) {
    const isWeChatStage2 = isWx && currentPhase === 'waiting_login' && currentSession.detail.includes('第 2/2 步')
    const detail = currentPhase === 'waiting_login'
      ? (detailLines(currentSession.detail).slice(1).join(' · ') || openPrompt)
      : (elements.autoSync.checked ? `${openPrompt}；获取后自动同步` : `${openPrompt}；获取 Code`)
    return {
      state: 'waiting',
      label: isWeChatStage2 ? '等待重连取 Code' : '等待打开农场',
      detail,
      phase: 'waiting_login',
      stepIndex: isWeChatStage2 ? 1 : 0,
    }
  }
  const syncing = accountSyncStates.get(targetKey)
  if (syncing) {
    const readingWeChatFriends = isWx && syncing.phase === 'code_captured' && syncing.detail.includes('读取身份与官方好友')
    const label = syncing.phase === 'syncing'
      ? '正在同步'
      : (syncing.phase === 'awaiting_confirm'
        ? '待确认同步'
        : (readingWeChatFriends ? '正在读取好友' : '已获取 Code'))
    return {
      state: 'working',
      label,
      detail: detailLines(syncing.detail).join(' · '),
      phase: syncing.phase,
      stepIndex: readingWeChatFriends ? 0 : plotStepIndex(syncing.phase),
    }
  }
  return null
}

function accountBusy() {
  return startPending
    || stopPending
    || modeSwitchPending
    || currentPhase === 'preparing_proxy'
    || Boolean(pendingSyncTarget)
}

function qqPlotRows() {
  const rows = currentIdentityCandidates.map(identity => ({
    targetKey: identity.qqNumber,
    name: identity.nickname || '未命名',
    subtitle: `QQ ${identity.qqNumber}`,
    avatarUrl: identity.avatarUrl || '',
    online: true,
    defaultIdleLabel: '未同步',
    onSync: () => syncAccount(identity.qqNumber),
  }))
  for (const [key, result] of accountResults) {
    if (isWeChatPlatformKey(key))
      continue
    if (!rows.some(row => row.targetKey === key)) {
      rows.push({
        targetKey: key,
        name: result.identity?.nickname || '未命名',
        subtitle: `QQ ${key} · 已退出登录`,
        avatarUrl: result.identity?.avatarUrl || '',
        online: false,
        defaultIdleLabel: '未同步',
        onSync: () => syncAccount(key),
      })
    }
  }
  return rows
}

function wechatAccountSubtitle(account) {
  const parts = []
  const displayName = account.accountName || account.nickname || ''
  if (account.nickname && account.nickname !== displayName)
    parts.push(account.nickname)
  if (account.gid)
    parts.push(`GID ${account.gid}`)
  else if (account.openId)
    parts.push(`OpenID ${account.openId.slice(0, 8)}…`)
  else
    parts.push(`ID ${account.accountId}`)
  return parts.join(' · ')
}

function wechatPlotRows() {
  const rows = wechatAccounts.map((account) => {
    const targetKey = `wx:${account.accountId}`
    const name = account.accountName || account.nickname || `微信账号 #${account.accountId}`
    return {
      targetKey,
      name,
      subtitle: wechatAccountSubtitle(account),
      avatarUrl: account.avatarUrl || '',
      online: true,
      defaultIdleLabel: account.running ? '运行中' : '已停止',
      idleTone: account.running ? 'live' : '',
      onSync: () => syncWeChatAccount({
        accountId: account.accountId,
        accountName: name,
        expectedGid: account.gid || null,
        expectedOpenId: account.openId || null,
      }),
    }
  })

  if (liveAccountState('wx:new') || accountResults.has('wx:new') || codeQqNumbers.has('wx:new')) {
    const newName = wechatPendingNewName || accountResults.get('wx:new')?.identity?.nickname || '新增微信账号'
    rows.unshift({
      targetKey: 'wx:new',
      name: newName,
      subtitle: '微信 · 新建账号',
      avatarUrl: '',
      online: true,
      defaultIdleLabel: '未同步',
      onSync: () => syncWeChatAccount({ accountId: null, accountName: newName }),
    })
  }
  return rows
}

function plotStepIndex(phase) {
  return { waiting_login: 0, code_captured: 1, awaiting_confirm: 1, syncing: 2 }[phase] ?? -1
}

function buildPlotRow(row) {
  const { targetKey, name, subtitle, avatarUrl, online, defaultIdleLabel, idleTone, onSync } = row
  const live = liveAccountState(targetKey)
  const result = accountResults.get(targetKey)
  const view = live || result || { state: 'idle', label: defaultIdleLabel || '未同步', detail: '' }
  const glyph = {
    idle: 'seed',
    waiting: 'sprout',
    working: 'sprout',
    success: 'ripe',
    captured: 'ripe',
    failed: 'wilted',
  }[view.state]

  const item = document.createElement('li')
  item.className = 'plot'
  item.dataset.state = view.state
  if (view.state === 'idle' && idleTone)
    item.dataset.tone = idleTone
  if (!online)
    item.classList.add('offline')

  const avatar = document.createElement('span')
  avatar.className = 'plot-avatar'
  avatar.textContent = Array.from(name)[0] || '?'
  if (avatarUrl) {
    const image = document.createElement('img')
    image.alt = ''
    image.referrerPolicy = 'no-referrer'
    image.src = avatarUrl
    image.addEventListener('error', () => image.remove())
    avatar.append(image)
  }
  const badge = document.createElement('span')
  badge.className = 'plot-glyph'
  badge.innerHTML = plotGlyphs[glyph]
  avatar.append(badge)

  const who = document.createElement('div')
  who.className = 'plot-who'
  const nameElement = document.createElement('strong')
  nameElement.textContent = name
  const subElement = document.createElement('span')
  subElement.textContent = subtitle
  subElement.title = subtitle
  who.append(nameElement, subElement)

  const state = document.createElement('div')
  state.className = 'plot-state'
  const label = document.createElement('b')
  label.textContent = view.label
  if (result && !live && result.at) {
    const time = document.createElement('time')
    time.textContent = formatClock(result.at)
    label.append(time)
  }
  const detail = document.createElement('small')
  detail.textContent = view.detail || ''
  detail.title = view.detail || ''
  state.append(label, detail)

  const actions = document.createElement('div')
  actions.className = 'plot-actions'
  const protocolMode = isProtocolMode()
  const busy = accountBusy()
  const anotherWaiting = currentSession.active
    && !currentSession.protocolMode
    && currentSession.armedQq
    && currentSession.armedQq !== targetKey
  if (view.state === 'waiting') {
    actions.append(plotButton('取消', 'plot-secondary', `取消同步 ${name}`, () => cancelAccountSync(), stopPending))
  }
  else if (view.state !== 'working') {
    const actionNoun = elements.autoSync.checked ? '同步' : '获取'
    const labelText = result
      ? `重新${actionNoun}`
      : (anotherWaiting ? `切换${actionNoun}` : (elements.autoSync.checked ? '同步' : '获取 Code'))
    const disabled = !online || busy || protocolMode || stopPending
    actions.append(plotButton(labelText, result ? 'plot-secondary' : 'plot-primary', `${labelText} ${name}`, onSync, disabled))
  }
  if (codeQqNumbers.has(targetKey) && !live)
    actions.append(plotButton('复制 Code', 'plot-secondary', `复制 ${name} 的 Code`, () => copyCode(targetKey), false))

  item.append(avatar, who, state, actions)

  const active = live ? (live.stepIndex ?? plotStepIndex(live.phase)) : -1
  if (active >= 0) {
    const steps = document.createElement('ol')
    steps.className = 'plot-steps'
    for (const [index, text] of ['打开农场', '获取 Code', elements.autoSync.checked ? '同步到服务器' : '可复制'].entries()) {
      const step = document.createElement('li')
      step.textContent = text
      step.classList.toggle('done', index < active)
      step.classList.toggle('active', index === active)
      steps.append(step)
    }
    item.append(steps)
  }
  return item
}

function plotButton(text, className, ariaLabel, onClick, disabled) {
  const button = document.createElement('button')
  button.type = 'button'
  button.className = className
  button.textContent = text
  button.setAttribute('aria-label', ariaLabel)
  button.disabled = disabled
  button.addEventListener('click', onClick)
  return button
}

// 把常见网络错误转成一句可操作的提示；完整原文放进悬停提示，便于排查。
function friendlyServerError(message) {
  const text = String(message || '').trim()
  const host = /https?:\/\/([^/\s)]+)/i.exec(text)?.[1] || '服务器'
  if (/10061|积极拒绝|connection refused|ECONNREFUSED/i.test(text))
    return `无法连接 ${host}，请确认服务器已启动、地址正确`
  if (/10060|timed out|timeout|超时/i.test(text))
    return `连接 ${host} 超时，请检查网络或服务器地址`
  if (/11001|不知道这样的主机|no such host|failed to lookup|dns error/i.test(text))
    return `找不到 ${host}，请检查服务器地址`
  if (/certificate|ssl|tls handshake|证书/i.test(text))
    return `与 ${host} 的 HTTPS 连接失败，请检查证书或服务器地址`
  return text
}

// 服务器错误只显示一处：列表为空时由空状态说明，列表有内容时才追加到状态行。
function renderWeChatStatusBar(listHasRows) {
  elements.wechatDot.classList.toggle('online', Boolean(wechatLocalStatus.running))
  if (!hasWeChatResult) {
    elements.wechatStatusText.textContent = '正在检测本机微信…'
    return
  }
  let baseText
  if (wechatLocalStatus.miniProgramRunning)
    baseText = '已检测到微信及农场小程序'
  else if (wechatLocalStatus.running)
    baseText = `已检测到本机微信（${wechatLocalStatus.processName || 'WeChat'}）`
  else
    baseText = '未检测到本机微信，点同步后打开微信即可'

  elements.wechatStatusText.textContent = baseText
  if (wechatServerError && listHasRows) {
    const error = document.createElement('span')
    error.className = 'wechat-bar-error'
    error.textContent = friendlyServerError(wechatServerError)
    error.title = wechatServerError
    elements.wechatStatusText.append(' · ', error)
  }
}

function renderAccounts() {
  const protocolMode = isProtocolMode()
  elements.accountsCard.classList.toggle('hidden', protocolMode)
  renderCaptureCard()
  if (protocolMode)
    return
  const isWx = activePlatform === 'wx'
  const rows = isWx ? wechatPlotRows() : qqPlotRows()
  const focusedLabel = document.activeElement?.closest('#plotList') ? document.activeElement.getAttribute('aria-label') : null
  elements.plotList.replaceChildren(...rows.map(buildPlotRow))
  if (focusedLabel) {
    const next = [...elements.plotList.querySelectorAll('button')].find(button => button.getAttribute('aria-label') === focusedLabel)
    next?.focus()
  }
  elements.tabQqCount.textContent = currentIdentityCandidates.length ? String(currentIdentityCandidates.length) : ''
  elements.tabWxCount.textContent = hasWeChatResult && wechatAccounts.length ? String(wechatAccounts.length) : ''
  elements.plotEmpty.classList.toggle('hidden', rows.length > 0)
  elements.plotEmptyDetail.title = ''
  if (!rows.length) {
    if (isWx) {
      if (!hasWeChatResult) {
        elements.plotEmptyTitle.textContent = '正在读取微信账号'
        elements.plotEmptyDetail.textContent = '正在检测本机微信与服务器列表…'
      }
      else if (!wechatServerConfigured) {
        elements.plotEmptyTitle.textContent = '暂未配置服务器或 Token'
        elements.plotEmptyDetail.textContent = '配置后可拉取已有账号，也可直接新增获取'
      }
      else if (wechatServerError) {
        elements.plotEmptyTitle.textContent = '无法拉取服务器微信账号'
        elements.plotEmptyDetail.textContent = friendlyServerError(wechatServerError)
        elements.plotEmptyDetail.title = wechatServerError
      }
      else {
        elements.plotEmptyTitle.textContent = '服务器暂无微信账号'
        elements.plotEmptyDetail.textContent = '填写备注点击“新增并同步”，再进入农场小程序'
      }
    }
    else {
      elements.plotEmptyTitle.textContent = hasIdentityResult
        ? (isManualIdentity() ? '还没有用过的 QQ 号' : '未检测到已登录的 QQ')
        : (isManualIdentity() ? '填写 QQ 号开始同步' : '正在读取本机 QQ')
      elements.plotEmptyDetail.textContent = hasIdentityResult
        ? (currentIdentityError || (isManualIdentity() ? '在下方填写当前登录的 QQ 号' : '登录 QQ 后会自动显示'))
        : (isManualIdentity() ? '用过的账号会保存在这里' : '登录后的 QQ 会自动显示')
    }
  }
  if (isWx)
    renderWeChatStatusBar(rows.length > 0)
  syncPlatformTabs()
  syncWeChatFormState()
  renderSessionTally()
}

function renderSessionTally() {
  const isWx = activePlatform === 'wx'
  const synced = [...accountResults.entries()]
    .filter(([key, result]) => result.state === 'success' && (isWx ? isWeChatPlatformKey(key) : !isWeChatPlatformKey(key)))
    .length
  const total = isWx ? wechatAccounts.length : currentIdentityCandidates.length
  const show = !isProtocolMode() && synced > 0
  elements.sessionTally.classList.toggle('hidden', !show)
  if (show)
    elements.sessionTally.textContent = total ? `已同步 ${synced} / ${total}` : `已同步 ${synced}`
}

function showStatusToast(status) {
  const config = status.phase === 'waiting_login' && String(status.title || '').includes('已读取好友')
    ? { type: 'info', duration: 8000 }
    : {
      awaiting_confirm: { type: 'warning', duration: 12000 },
      completed: { type: 'success', duration: 6000 },
      stopped: { type: 'info', duration: 4200 },
      protocol_listening: { type: 'success', duration: 8000 },
      identity_changed: { type: 'warning', duration: 9000 },
      error: { type: 'error', duration: 10000 },
    }[status.phase]
  if (!config)
    return
  const suffix = status.target_qq ? `-${status.target_qq}` : ''
  showToast(status.detail || status.title, {
    ...config,
    id: `capture-status-${status.phase}${suffix}`,
    title: status.title,
  })
}

function describeTarget(targetKey, explicitPlatform) {
  const platform = targetPlatformForKey(targetKey, explicitPlatform)
  const target = identityByTarget(targetKey, platform) || accountResults.get(targetKey)?.identity
  if (platform === 'wx') {
    const name = target?.nickname || wechatPendingNewName || (targetKey === 'wx:new' ? '新增微信账号' : targetKey.replace(/^wx:/, '微信 #'))
    return `微信·${name}`
  }
  return target ? `${target.nickname || '未命名'}（QQ ${target.qqNumber}）` : `QQ ${targetKey}`
}

function sessionCopy(status) {
  const port = status.proxy_port || elements.proxyPort.value || 8899
  const title = `127.0.0.1:${port}`
  const phase = status.phase || 'idle'

  if (phase === 'preparing_proxy') {
    return {
      title,
      badge: '启动中',
      badgeTone: 'active',
      detail: isManualIdentity() ? (status.detail || '') : '',
    }
  }

  if (status.protocol_mode) {
    return {
      title,
      badge: status.windows_system_proxy ? '协议监听中 · 系统代理' : '协议监听中',
      badgeTone: 'protocol',
      detail: '',
    }
  }

  if (!status.session_active) {
    if (phase === 'error' || phase === 'identity_changed') {
      return {
        title,
        badge: '异常',
        badgeTone: 'error',
        detail: status.detail || status.title || '',
      }
    }
    if (phase === 'stopped') {
      return {
        title,
        badge: '已停止',
        badgeTone: 'idle',
        detail: status.detail || '',
      }
    }
    return {
      title,
      badge: '未启动',
      badgeTone: 'idle',
      detail: (status.title === '清理完成' || status.title === '协议模式已清理') ? (status.detail || '') : '',
    }
  }

  const badge = status.windows_system_proxy ? '监听中 · 系统代理' : '监听中'
  const badgeTone = 'active'
  const armedQq = status.armed_qq
  if (armedQq) {
    const armedPlatform = status.armed_platform || targetPlatformForKey(armedQq)
    const who = describeTarget(armedQq, armedPlatform)
    let prompt = '在这个 QQ 里打开农场'
    if (armedPlatform === 'wx') {
      const detail = String(status.detail || '')
      if (detail.includes('第 2/2 步'))
        prompt = '已读取好友，等待重连或重新进入小程序'
      else if (detail.includes('第 1/2 步'))
        prompt = '打开「QQ经典农场」小程序读取好友'
      else
        prompt = '打开「QQ经典农场」小程序获取 Code'
    }
    return {
      title,
      badge,
      badgeTone,
      detail: `${who} · ${prompt}`,
    }
  }

  if (accountSyncStates.size > 0) {
    const [syncingKey] = accountSyncStates.keys()
    const who = describeTarget(syncingKey)
    const extra = accountSyncStates.size > 1 ? ` 等 ${accountSyncStates.size} 个账号` : ''
    return {
      title,
      badge,
      badgeTone,
      detail: `${who}${extra} 正在后台同步 · 可选择下一个账号`,
    }
  }

  const detail = status.detail && status.detail !== '选择账号继续同步' ? status.detail : ''
  return { title, badge, badgeTone, detail }
}

function renderStatus(status, { notify = false } = {}) {
  const phase = status.phase || 'idle'
  const previousPhase = currentPhase
  const previousDetail = currentSession.detail
  const previousTarget = currentSession.target
  currentPhase = phase
  if (status.protocol_mode) {
    protocolModeUnlocked = true
    savedProtocolCapture = true
    elements.protocolCapture.checked = true
    syncDeveloperControls()
  }
  currentSession = {
    active: Boolean(status.session_active),
    protocolMode: Boolean(status.protocol_mode),
    proxyPort: status.proxy_port || null,
    windowsSystemProxy: Boolean(status.windows_system_proxy),
    armedQq: status.armed_qq || null,
    armedPlatform: status.armed_platform || null,
    target: status.target_qq || null,
    targetPlatform: status.target_platform || null,
    detail: status.detail || '',
  }
  const targetQq = status.target_qq
  if (phase === 'preparing_proxy') {
    accountSyncStates.clear()
    codeQqNumbers.clear()
  }
  else if (phase === 'waiting_login' && targetQq) {
    accountSyncStates.delete(targetQq)
  }
  else if ((phase === 'code_captured' || phase === 'syncing' || phase === 'awaiting_confirm') && targetQq) {
    accountSyncStates.set(targetQq, { phase, detail: status.detail || '' })
    if (status.code_available)
      codeQqNumbers.add(targetQq)
  }
  else if ((phase === 'completed' || phase === 'error' || phase === 'identity_changed') && targetQq) {
    accountSyncStates.delete(targetQq)
    if (status.code_available)
      codeQqNumbers.add(targetQq)
    else
      codeQqNumbers.delete(targetQq)
  }
  else if (phase === 'stopped' || phase === 'idle') {
    accountSyncStates.clear()
    hideConfirmSync()
    if (!status.code_available)
      codeQqNumbers.clear()
  }

  if (phase === 'awaiting_confirm')
    showConfirmSync(status)
  else if (phase !== 'syncing' && phase !== 'code_captured' && phase !== 'awaiting_confirm')
    hideConfirmSync()

  const changed = phase !== previousPhase || currentSession.detail !== previousDetail || currentSession.target !== previousTarget
  if (notify && changed)
    rememberAccountResult(status)
  const isProtocolListening = Boolean(currentSession.active && currentSession.protocolMode)
  const isActive = currentSession.active || phase === 'preparing_proxy'
  const isError = phase === 'error' || phase === 'identity_changed'
  const copy = sessionCopy(status)
  renderEndpoint(copy.title)
  elements.statusBadge.textContent = copy.badge
  elements.statusBadge.dataset.tone = copy.badgeTone
  const detail = status.capture_directory && parseCaptureSummary(copy.detail)
    ? copy.detail.split(' · ')[0]
    : copy.detail
  elements.statusDetail.textContent = detail
  elements.statusDetail.classList.toggle('hidden', !detail)
  currentCaptureDirectory = status.capture_directory || ''
  elements.captureDirectory.classList.toggle('hidden', !currentCaptureDirectory)
  elements.captureDirectoryPath.textContent = currentCaptureDirectory
  elements.captureDirectoryPath.title = currentCaptureDirectory
  updateCaptureSession(status)
  elements.statusSignal.className = `status-signal${isActive ? ' active' : ''}${isProtocolListening ? ' protocol' : ''}${isError && !isActive ? ' error' : ''}`
  elements.sessionCard.classList.toggle('running', isActive)
  renderAccounts()
  syncTaskUi()
  if (notify && changed)
    showStatusToast(status)
}

// 会话目录名为 session-<开始时间毫秒>，据此恢复开始时间，重启应用后计时仍准确。
function captureStartFromDirectory(directory) {
  const match = /session-(\d{12,})/.exec(String(directory || ''))
  const value = match ? Number(match[1]) : Number.NaN
  return Number.isFinite(value) && value > 0 && value <= Date.now() + 60_000 ? value : null
}

// 停止汇总形如「… · 2 个连接 · 17 条消息 · 2.0 KiB」。
function parseCaptureSummary(detail) {
  const text = String(detail || '')
  const connections = /(\d+)\s*个连接/.exec(text)
  const messages = /(\d+)\s*条消息/.exec(text)
  if (!connections || !messages)
    return null
  const size = /(\d+(?:\.\d+)?)\s*(B|KiB|MiB)(?![A-Za-z])/.exec(text)
  return {
    connections: connections[1],
    messages: messages[1],
    size: size ? { value: size[1], unit: size[2] } : null,
  }
}

function formatDuration(milliseconds) {
  const total = Math.max(0, Math.floor(milliseconds / 1000))
  const hours = Math.floor(total / 3600)
  const pad = value => String(value).padStart(2, '0')
  const rest = `${pad(Math.floor(total % 3600 / 60))}:${pad(total % 60)}`
  return hours ? `${hours}:${rest}` : rest
}

function updateCaptureSession(status) {
  const directory = status.capture_directory || ''
  if (!directory) {
    captureSession = null
    syncCaptureTicker()
    return
  }
  const live = Boolean(status.session_active && status.protocol_mode)
  if (captureSession?.directory !== directory) {
    captureSession = {
      directory,
      startedAt: captureStartFromDirectory(directory),
      endedAt: null,
      observedLive: false,
      live,
      summary: null,
      pulseMessages: false,
    }
  }
  captureSession.live = live
  if (live) {
    captureSession.observedLive = true
    captureSession.endedAt = null
    captureSession.startedAt ??= Date.now()
  }
  else {
    if (captureSession.observedLive && !captureSession.endedAt)
      captureSession.endedAt = Date.now()
    // 停止汇总是最终值；解析不到时保留最后一次实时读数。
    captureSession.summary = parseCaptureSummary(status.detail) || captureSession.summary
  }
  syncCaptureTicker()
}

function syncCaptureTicker() {
  const shouldTick = Boolean(captureSession?.live)
  if (shouldTick && !captureTicker) {
    captureTicker = window.setInterval(() => { void tickCaptureSession() }, 1000)
    void tickCaptureSession()
  }
  else if (!shouldTick && captureTicker) {
    window.clearInterval(captureTicker)
    captureTicker = 0
  }
}

function formatCaptureBytes(bytes) {
  const value = Number(bytes) || 0
  if (value >= 1024 * 1024)
    return { value: (value / (1024 * 1024)).toFixed(2), unit: 'MiB' }
  if (value >= 1024)
    return { value: (value / 1024).toFixed(1), unit: 'KiB' }
  return { value: String(value), unit: 'B' }
}

// 监听期间每秒读取一次累计连接、消息与字节数；上一次请求未返回时只刷新计时。
async function tickCaptureSession() {
  const session = captureSession
  if (session?.live && !captureStatsPending) {
    captureStatsPending = true
    try {
      const stats = await invoke('get_protocol_capture_stats')
      if (stats && session === captureSession && session.live && stats.directory === session.directory) {
        const previous = Number(session.summary?.messages ?? 0)
        session.pulseMessages = Number(stats.messageCount) > previous
        session.summary = {
          connections: String(stats.connectionCount),
          messages: String(stats.messageCount),
          size: formatCaptureBytes(stats.totalBytes),
        }
      }
    }
    catch {
      // 读取失败时保留上一次读数，下一秒重试。
    }
    finally {
      captureStatsPending = false
    }
  }
  renderCaptureStats()
}

function captureStat(label, value, { unit = '', live = false, pulse = false } = {}) {
  const cell = document.createElement('div')
  cell.className = `capture-stat${live ? ' live' : ''}${pulse ? ' pulse' : ''}`
  const figure = document.createElement('dd')
  figure.textContent = value
  if (unit) {
    const small = document.createElement('small')
    small.textContent = unit
    figure.append(small)
  }
  const caption = document.createElement('dt')
  caption.textContent = label
  cell.append(figure, caption)
  return cell
}

function renderCaptureStats() {
  const session = captureSession
  if (!session) {
    elements.captureStats.replaceChildren()
    return
  }
  const cells = []
  const started = session.startedAt ? new Date(session.startedAt) : null
  if (session.live)
    cells.push(captureStat('时长', started ? formatDuration(Date.now() - session.startedAt) : '—', { live: true }))
  else if (started && session.endedAt)
    cells.push(captureStat('时长', formatDuration(session.endedAt - session.startedAt)))
  else if (started)
    cells.push(captureStat('开始', formatClock(started)))

  const summary = session.summary
  if (session.live || summary) {
    cells.push(captureStat('连接', summary?.connections ?? '—'))
    cells.push(captureStat('消息', summary?.messages ?? '—', { pulse: session.live && session.pulseMessages }))
    cells.push(captureStat('数据', summary?.size?.value ?? '—', { unit: summary?.size?.unit || '' }))
  }
  session.pulseMessages = false
  elements.captureStats.replaceChildren(...cells)
  elements.captureStats.classList.toggle('hidden', !cells.length)
}

function renderCaptureCard() {
  const show = isProtocolMode() || Boolean(captureSession)
  elements.captureCard.classList.toggle('hidden', !show)
  if (!show)
    return
  const session = captureSession
  elements.captureEmpty.classList.toggle('hidden', Boolean(session))
  if (!session) {
    elements.captureState.textContent = ''
    elements.captureState.dataset.tone = 'idle'
    elements.captureStats.replaceChildren()
    elements.captureStats.classList.add('hidden')
    return
  }
  elements.captureState.dataset.tone = session.live ? 'live' : 'idle'
  elements.captureState.textContent = session.live
    ? '记录中'
    : (session.endedAt ? `已结束 ${formatClock(new Date(session.endedAt))}` : '已结束')
  renderCaptureStats()
}

async function saveSettings() {
  setBusy(elements.saveButton, true, '保存中…')
  showMessage('')
  try {
    const result = await invoke('save_settings', settingsPayload())
    fillSettings(result)
    elements.serverToken.value = ''
    const message = isProtocolMode()
      ? '协议模式配置已保存。'
      : '设置已保存并生效。'
    showMessage(message, { type: 'success', title: '设置已保存' })
    if (activePlatform === 'wx')
      void loadWeChatAccounts({ notify: false })
  }
  catch (error) {
    showMessage(String(error), { type: 'error', title: '保存设置失败' })
  }
  finally {
    setBusy(elements.saveButton, false)
    syncTaskUi()
  }
}

async function testConnection() {
  setBusy(elements.testButton, true, '测试中…')
  showMessage('')
  try {
    const payload = settingsPayload()
    const result = await invoke('test_connection', {
      serverUrl: payload.settings.server_url,
      token: payload.token,
    })
    showMessage(`已连接到服务器，当前用户：${result.username}（${result.role}）。`, { type: 'success', title: '服务器连接正常' })
  }
  catch (error) {
    showMessage(String(error), { type: 'error', title: '服务器连接失败' })
  }
  finally {
    setBusy(elements.testButton, false)
    syncTaskUi()
  }
}

async function startCapture(windowsSystemProxy = false) {
  if (startPending || stopPending || modeSwitchPending)
    return
  if (currentSession.active && (!windowsSystemProxy || currentSession.windowsSystemProxy))
    return
  const alreadyListening = currentSession.active
  const focusStop = windowsSystemProxy && document.activeElement === elements.systemProxyButton
  showMessage('')
  startPending = true
  if (windowsSystemProxy)
    setBusy(elements.systemProxyButton, true, '正在启用…')
  renderAccounts()
  syncTaskUi()
  try {
    if (!alreadyListening) {
      const saved = await invoke('save_settings', settingsPayload())
      savedProtocolCapture = saved.settings.protocol_capture === true
      elements.serverToken.value = ''
    }
    await invoke('start_capture', { windowsSystemProxy })
  }
  catch (error) {
    const title = windowsSystemProxy ? '无法启用 Windows 系统代理' : (isProtocolMode() ? '无法启动协议监听' : '无法启动代理')
    showMessage(String(error), { type: 'error', title, duration: 10000 })
  }
  finally {
    startPending = false
    if (windowsSystemProxy)
      setBusy(elements.systemProxyButton, false)
    renderAccounts()
    syncTaskUi()
    if (focusStop)
      (currentSession.windowsSystemProxy ? elements.stopButton : elements.systemProxyButton).focus()
  }
}

async function syncAccount(qqNumber) {
  if (pendingSyncTarget || startPending || stopPending)
    return
  showMessage('')
  const firstStart = !currentSession.active
  pendingSyncTarget = qqNumber
  startPending = firstStart
  renderAccounts()
  syncTaskUi()
  try {
    if (firstStart) {
      preferredQqNumber = qqNumber
      const saved = await invoke('save_settings', settingsPayload())
      savedProtocolCapture = saved.settings.protocol_capture === true
      elements.serverToken.value = ''
    }
    await invoke('sync_account', { qqNumber })
    dismissToast('identity-unavailable')
  }
  catch (error) {
    const identity = identityByQqNumber(qqNumber)
    const title = firstStart ? '无法启动同步' : `无法切换到 ${identity?.nickname || `QQ ${qqNumber}`}`
    showMessage(String(error), { type: 'error', title, duration: 10000 })
  }
  finally {
    pendingSyncTarget = null
    startPending = false
    renderAccounts()
    syncTaskUi()
  }
}

async function syncWeChatAccount({ accountId = null, accountName = '', expectedGid = null, expectedOpenId = null } = {}) {
  if (pendingSyncTarget || startPending || stopPending)
    return
  showMessage('')
  const targetKey = accountId ? `wx:${accountId}` : 'wx:new'
  const firstStart = !currentSession.active
  pendingSyncTarget = targetKey
  startPending = firstStart
  if (!accountId)
    wechatPendingNewName = String(accountName || '').trim()
  renderAccounts()
  syncTaskUi()
  try {
    if (firstStart) {
      const saved = await invoke('save_settings', settingsPayload())
      savedProtocolCapture = saved.settings.protocol_capture === true
      elements.serverToken.value = ''
    }
    await invoke('sync_wechat_account', {
      accountId: accountId || null,
      accountName: accountName || null,
      expectedGid: expectedGid || null,
      expectedOpenId: expectedOpenId || null,
    })
  }
  catch (error) {
    const displayName = accountName || (accountId ? `微信账号 #${accountId}` : '新增微信账号')
    const title = firstStart ? '无法启动微信同步' : `无法切换到 ${displayName}`
    showMessage(String(error), { type: 'error', title, duration: 10000 })
  }
  finally {
    pendingSyncTarget = null
    startPending = false
    renderAccounts()
    syncTaskUi()
  }
}

async function loadWeChatAccounts({ notify = true } = {}) {
  if (notify && activePlatform === 'wx')
    elements.detectQqButton.classList.add('spinning')
  try {
    if (!wechatRequest)
      wechatRequest = invoke('list_wechat_accounts').finally(() => { wechatRequest = null })
    const result = await wechatRequest
    wechatLocalStatus = result?.localStatus || { running: false, miniProgramRunning: false, processName: '' }
    wechatAccounts = Array.isArray(result?.accounts) ? result.accounts : []
    wechatServerConfigured = Boolean(result?.serverConfigured)
    wechatServerError = result?.serverError || ''
    hasWeChatResult = true
    if (activePlatform === 'wx')
      renderAccounts()
    if (notify) {
      const localSummary = wechatLocalStatus.running ? '已检测到本机微信' : '未检测到本机微信'
      const serverSummary = wechatServerError
        ? friendlyServerError(wechatServerError)
        : (wechatServerConfigured ? `拉取到 ${wechatAccounts.length} 个微信账号` : '服务器未配置（可本地获取 Code）')
      showToast(`${localSummary} · ${serverSummary}`, {
        type: wechatServerError ? 'warning' : 'success',
        title: '微信状态已刷新',
        id: 'wechat-refresh',
      })
    }
  }
  catch (error) {
    hasWeChatResult = true
    wechatServerError = String(error)
    if (activePlatform === 'wx')
      renderAccounts()
    if (notify)
      showMessage(String(error), { type: 'warning', title: '刷新微信账号失败', duration: 9000, id: 'wechat-refresh' })
  }
  finally {
    if (notify && activePlatform === 'wx')
      elements.detectQqButton.classList.remove('spinning')
  }
}

async function toggleProtocolMode() {
  if (modeSwitchPending)
    return
  const enabled = elements.protocolCapture.checked
  modeSwitchPending = true
  syncTaskUi()
  renderAccounts()
  showMessage('')
  try {
    const result = await invoke('set_protocol_capture', { enabled })
    savedProtocolCapture = result.settings.protocol_capture === true
    elements.protocolCapture.checked = protocolModeUnlocked && savedProtocolCapture
    if (currentSession.active && !enabled) {
      showToast('已切回账号模式，代理保持运行。', {
        type: 'success',
        title: '已退出协议模式',
        id: 'protocol-mode-switch',
      })
    }
  }
  catch (error) {
    elements.protocolCapture.checked = !enabled
    showMessage(String(error), { type: 'error', title: '切换协议模式失败' })
  }
  finally {
    modeSwitchPending = false
    syncTaskUi()
    renderAccounts()
  }
}

async function saveSyncOptions() {
  syncTaskUi()
  renderAccounts()
  try {
    await invoke('save_sync_options', {
      autoSync: elements.autoSync.checked,
      syncOfficialFriends: elements.syncOfficialFriends.checked,
    })
  }
  catch (error) {
    showToast(String(error), { type: 'warning', title: '同步开关未保存', id: 'sync-options-setting' })
  }
}

async function cancelAccountSync() {
  try {
    await invoke('cancel_account_sync')
  }
  catch (error) {
    showToast(String(error), { type: 'warning', title: '无法取消' })
  }
}

async function stopCapture() {
  if (stopPending)
    return
  stopPending = true
  setBusy(elements.stopButton, true, '正在清理…')
  syncTaskUi()
  renderAccounts()
  try {
    await invoke('stop_capture')
  }
  catch (error) {
    showMessage(String(error), { type: 'error', title: '停止失败' })
  }
  finally {
    stopPending = false
    setBusy(elements.stopButton, false)
    syncTaskUi()
    renderAccounts()
  }
}

async function cleanupNetwork() {
  setBusy(elements.cleanupButton, true, '清理中…')
  try {
    await invoke('cleanup_network')
    showMessage('代理配置已恢复，临时证书已清理。', { type: 'success', title: '清理完成' })
  }
  catch (error) {
    showMessage(String(error), { type: 'error', title: '网络清理失败' })
  }
  finally {
    setBusy(elements.cleanupButton, false)
  }
}

async function copyCode(qqNumber) {
  try {
    const code = await invoke('get_captured_code', { qqNumber: qqNumber || null })
    await navigator.clipboard.writeText(code)
    showMessage('Code 已复制到剪贴板，请尽快使用。', { type: 'success', title: '复制成功' })
  }
  catch (error) {
    showMessage(String(error), { type: 'error', title: '复制 Code 失败' })
  }
}

async function copyCaptureDirectory() {
  if (!currentCaptureDirectory)
    return
  try {
    await navigator.clipboard.writeText(currentCaptureDirectory)
    showToast('完整日志路径已复制。', { type: 'success', title: '复制成功', id: 'capture-directory' })
  }
  catch (error) {
    showToast(String(error), { type: 'error', title: '复制路径失败' })
  }
}

async function openCaptureDirectory() {
  if (!currentCaptureDirectory)
    return
  setBusy(elements.openCaptureDirectoryButton, true, '打开中…')
  try {
    await invoke('open_capture_directory')
  }
  catch (error) {
    showToast(String(error), { type: 'error', title: '打开目录失败' })
  }
  finally {
    setBusy(elements.openCaptureDirectoryButton, false)
  }
}

function identityByQqNumber(qqNumber) {
  return currentIdentityCandidates.find(identity => identity.qqNumber === qqNumber) || null
}

function sameAccounts(next) {
  return next.length === currentIdentityCandidates.length
    && next.every((identity, index) => {
      const current = currentIdentityCandidates[index]
      return identity.qqNumber === current.qqNumber
        && identity.nickname === current.nickname
        && identity.avatarUrl === current.avatarUrl
    })
}

function isTransientIdentityError(message) {
  const text = String(message || '')
  return text.includes('正在变化') || text.includes('超过 2 秒') || text.includes('发生异常')
}

async function detectLocalQq({ notify = true } = {}) {
  if (notify && activePlatform === 'qq')
    elements.detectQqButton.classList.add('spinning')
  try {
    if (!identityRequest)
      identityRequest = invoke('detect_local_qqs').finally(() => { identityRequest = null })
    const identities = await identityRequest
    const next = Array.isArray(identities) ? identities : []
    const changed = !hasIdentityResult || currentIdentityError || !sameAccounts(next)
    consecutiveIdentityFailures = 0
    hasIdentityResult = true
    currentIdentityError = ''
    currentIdentityCandidates = next
    if (changed && activePlatform === 'qq')
      renderAccounts()
    if (notify)
      showToast(next.length ? `检测到 ${next.length} 个已登录的 QQ。` : (isManualIdentity() ? '还没有已用过的 QQ 号，请先填写。' : '没有检测到已登录的 Windows QQ。'), { type: next.length ? 'success' : 'warning', title: '账号列表已刷新', id: 'identity-unavailable' })
  }
  catch (error) {
    consecutiveIdentityFailures += 1
    const message = String(error)
    if (!notify && currentIdentityCandidates.length > 0 && consecutiveIdentityFailures < 2 && isTransientIdentityError(message))
      return
    const changed = !hasIdentityResult || currentIdentityError !== message || currentIdentityCandidates.length
    hasIdentityResult = true
    currentIdentityCandidates = []
    currentIdentityError = message
    if (changed && activePlatform === 'qq')
      renderAccounts()
    if (notify)
      showMessage(message, { type: 'warning', title: '未检测到可确认的 QQ', duration: 9000, id: 'identity-unavailable' })
  }
  finally {
    if (notify && activePlatform === 'qq')
      elements.detectQqButton.classList.remove('spinning')
  }
}

function startIdentityMonitor() {
  const refresh = () => {
    if (document.hidden)
      return
    if (activePlatform === 'qq')
      void detectLocalQq({ notify: false })
  }
  window.setInterval(refresh, identityPollInterval)
  window.addEventListener('focus', () => {
    if (document.hidden)
      return
    if (activePlatform === 'wx')
      void loadWeChatAccounts({ notify: false })
    else
      void detectLocalQq({ notify: false })
  })
  document.addEventListener('visibilitychange', refresh)
}

function showConfirmSync(status) {
  pendingConfirmQq = status.target_qq || ''
  elements.confirmSyncDetail.textContent = status.detail || `请确认同步 ${describeTarget(pendingConfirmQq, status.target_platform)}`
  elements.confirmSync.classList.remove('hidden')
}

function hideConfirmSync() {
  elements.confirmSync.classList.add('hidden')
}

async function confirmPendingSync() {
  if (!pendingConfirmQq)
    return
  const qqNumber = pendingConfirmQq
  setBusy(elements.confirmSyncButton, true, '同步中…')
  try {
    await invoke('confirm_account_sync', { qqNumber })
    hideConfirmSync()
  }
  catch (error) {
    showMessage(String(error), { type: 'error', title: '同步被拒绝', duration: 10000 })
  }
  finally {
    setBusy(elements.confirmSyncButton, false)
  }
}

async function dismissPendingSync() {
  const qqNumber = pendingConfirmQq
  pendingConfirmQq = ''
  hideConfirmSync()
  if (qqNumber) {
    try {
      await invoke('dismiss_account_sync', { qqNumber })
    }
    catch {
      accountSyncStates.delete(qqNumber)
      renderAccounts()
    }
  }
  showToast('Code 仍可复制，未写入服务器。', { type: 'info', title: '已保留 Code' })
}

async function useManualQq(event) {
  event.preventDefault()
  const qqNumber = elements.manualQqNumber.value.trim()
  if (!qqNumber) {
    showMessage('请填写 QQ 号', { type: 'warning', title: '未填写账号' })
    return
  }
  preferredQqNumber = qqNumber
  await syncAccount(qqNumber)
  void detectLocalQq({ notify: false })
}

async function createWeChatAccount(event) {
  event.preventDefault()
  const accountName = elements.wechatNewName.value.trim()
  await syncWeChatAccount({ accountId: null, accountName })
}

async function bootstrap() {
  scrollArea.reset()
  await listen('capture-status', event => renderStatus(event.payload, { notify: true }))
  const data = await invoke('get_bootstrap')
  identityMode = data.identity_mode || 'detect'
  applyPlatformCopy()
  fillSettings(data)
  renderStatus(data.status)
  await detectLocalQq({ notify: false })
  if (data.startup_warning)
    showMessage(data.startup_warning, { type: 'error', title: '启动时发现网络恢复问题', duration: 10000 })
  startIdentityMonitor()
  void checkForUpdate({ silent: true })
}

elements.saveButton.addEventListener('click', saveSettings)
elements.testButton.addEventListener('click', testConnection)
elements.startButton.addEventListener('click', () => startCapture())
elements.systemProxyButton.addEventListener('click', () => startCapture(true))
elements.copyCaptureDirectoryButton.addEventListener('click', copyCaptureDirectory)
elements.openCaptureDirectoryButton.addEventListener('click', openCaptureDirectory)
elements.stopButton.addEventListener('click', stopCapture)
elements.cleanupButton.addEventListener('click', cleanupNetwork)
elements.checkUpdateButton.addEventListener('click', () => checkForUpdate())
elements.detectQqButton.addEventListener('click', () => {
  if (activePlatform === 'wx')
    void loadWeChatAccounts()
  else
    void detectLocalQq()
})
elements.tabQq.addEventListener('click', () => switchPlatform('qq'))
elements.tabWx.addEventListener('click', () => switchPlatform('wx'))
elements.installUpdateButton.addEventListener('click', installUpdate)
elements.versionChip.addEventListener('click', handleVersionChipClick)
elements.updateProxy.addEventListener('change', saveUpdateProxyPreference)
elements.updateProxyUrl.addEventListener('change', saveUpdateProxyPreference)
elements.updateProxyUrl.addEventListener('input', () => elements.updateProxyUrl.removeAttribute('aria-invalid'))
elements.updateProxyUrl.addEventListener('keydown', (event) => {
  if (event.key === 'Enter') {
    event.preventDefault()
    elements.updateProxyUrl.blur()
  }
})
elements.autoSync.addEventListener('change', () => {
  void saveSyncOptions()
})
elements.syncOfficialFriends.addEventListener('change', () => {
  void saveSyncOptions()
})
elements.protocolCapture.addEventListener('change', () => {
  void toggleProtocolMode()
})
elements.manualAccount.addEventListener('submit', useManualQq)
elements.wechatNewForm.addEventListener('submit', createWeChatAccount)
elements.confirmSyncButton.addEventListener('click', () => { void confirmPendingSync() })
elements.copyOnlyButton.addEventListener('click', () => { void dismissPendingSync() })
elements.proxyPort.addEventListener('input', () => {
  if (!currentSession.active && currentPhase !== 'preparing_proxy')
    syncModePresentation()
})
elements.toggleToken.addEventListener('click', () => {
  const hidden = elements.serverToken.type === 'password'
  elements.serverToken.type = hidden ? 'text' : 'password'
  elements.toggleToken.textContent = hidden ? '隐藏' : '显示'
})
bootstrap().catch(error => showMessage(String(error), { type: 'error', title: '应用初始化失败', duration: 10000 }))
