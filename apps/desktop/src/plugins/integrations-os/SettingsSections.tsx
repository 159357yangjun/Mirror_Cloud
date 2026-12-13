import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import {
  Check,
  ClipboardCopy,
  ExternalLink,
  Keyboard,
  LoaderCircle,
  MousePointerClick,
  Network,
  RefreshCw,
  RotateCcw,
  Shield,
  Workflow,
} from 'lucide-react'
import {
  copyText,
  getGlobalShortcutInfo,
  getLocalApiGuideUrl,
  getLocalApiInfo,
  getTyporaIntegrationInfo,
  getWindowsContextMenuInfo,
  installWindowsContextMenu,
  openExternalUrlOrReport,
  openTypora,
  regenerateLocalApiToken,
  setGlobalShortcutEnabled,
  uninstallWindowsContextMenu,
} from '../../lib/desktop'

/** integrations-os 插件设置分区：快捷集成（Typora/快捷键/右键菜单）。 */
export function IntegrationSettingsSection() {
  const queryClient = useQueryClient()
  const { data: typora, error: typoraError, isFetching: typoraChecking, refetch: refreshTypora } = useQuery({
    queryKey: ['typora-integration'],
    queryFn: getTyporaIntegrationInfo,
    refetchOnWindowFocus: false,
  })
  const { data: globalShortcut } = useQuery({
    queryKey: ['global-shortcut-integration'],
    queryFn: getGlobalShortcutInfo,
    refetchOnWindowFocus: false,
  })
  const { data: contextMenu } = useQuery({
    queryKey: ['windows-context-menu-integration'],
    queryFn: getWindowsContextMenuInfo,
    refetchOnWindowFocus: false,
  })
  const [copiedCommand, setCopiedCommand] = useState(false)
  const [startingTypora, setStartingTypora] = useState(false)
  const [actionError, setActionError] = useState<string | null>(null)
  const shortcutMutation = useMutation({
    mutationFn: setGlobalShortcutEnabled,
    onSuccess: (info) => queryClient.setQueryData(['global-shortcut-integration'], info),
  })
  const installContextMenuMutation = useMutation({
    mutationFn: installWindowsContextMenu,
    onSuccess: (info) => queryClient.setQueryData(['windows-context-menu-integration'], info),
  })
  const uninstallContextMenuMutation = useMutation({
    mutationFn: uninstallWindowsContextMenu,
    onSuccess: (info) => queryClient.setQueryData(['windows-context-menu-integration'], info),
  })

  async function copyTyporaCommand() {
    if (!typora?.command) return
    try {
      await copyText(typora.command)
      setCopiedCommand(true)
      setActionError(null)
      window.setTimeout(() => setCopiedCommand(false), 1400)
    } catch (error) {
      setActionError(String(error))
    }
  }
  async function launchTypora() {
    try {
      await openTypora()
      setActionError(null)
    } catch (error) {
      setActionError(String(error))
    }
  }
  async function startTyporaSetup() {
    if (!typora?.command) return
    setStartingTypora(true)
    try {
      await copyText(typora.command)
      await openTypora()
      setCopiedCommand(true)
      setActionError(null)
      window.setTimeout(() => setCopiedCommand(false), 1400)
    } catch (error) {
      setActionError(String(error))
    } finally {
      setStartingTypora(false)
    }
  }

  return (
    <>
      <section className="mt-8 rounded-[24px] border border-indigo-100 bg-gradient-to-br from-indigo-50/80 via-white to-white p-5">
        <div className="flex flex-wrap items-start justify-between gap-4">
          <div>
            <div className="flex items-center gap-2 text-sm font-semibold text-indigo-950"><Workflow size={17} /> Typora 集成</div>
            <p className="mt-1 max-w-2xl text-xs leading-6 text-indigo-700">Typora 的“自定义命令”会调用 镜云自动维护的上传链，并在上传成功后依次执行当前已启用插件，再把最终公网 URL 返回给 Typora。</p>
          </div>
          <button onClick={() => void refreshTypora()} className="flex items-center gap-1.5 rounded-xl border border-indigo-100 bg-white px-3 py-2 text-xs font-medium text-indigo-700">
            {typoraChecking ? <LoaderCircle size={13} className="animate-spin" /> : <RefreshCw size={13} />}重新检测
          </button>
        </div>
        {typoraError && (
          <div className="mt-4 rounded-2xl border border-red-100 bg-red-50/70 px-4 py-3">
            <div className="text-xs font-medium text-red-700">无法检查 Typora 桥接状态</div>
            <div className="mt-1 text-[11px] leading-5 text-red-600">{String(typoraError).replace(/^Error:\s*/i, '')}</div>
            <button onClick={() => void refreshTypora()} className="mt-2 rounded-lg border border-red-200 px-3 py-1.5 text-[11px] font-medium text-red-700">重新检查</button>
          </div>
        )}
        {!typoraError && (
          <div className={`mt-4 rounded-2xl border px-4 py-3 ${typora?.ready ? 'border-emerald-100 bg-emerald-50/70' : 'border-amber-100 bg-amber-50/70'}`}>
            <div className="flex items-start gap-3">
              <div className={`mt-0.5 grid size-7 place-items-center rounded-lg ${typora?.ready ? 'bg-emerald-100 text-emerald-700' : 'bg-amber-100 text-amber-700'}`}>
                {typora?.ready ? <Check size={14} /> : <Workflow size={14} />}
              </div>
              <div className="min-w-0 flex-1">
                <div className="text-xs font-semibold text-slate-800">{typora?.ready ? 'Typora 命令已就绪' : '尚未检测到 Typora 命令'}</div>
                <p className="mt-1 text-[11px] leading-5 text-slate-500">
                  {typora?.ready ? '当前命令由默认上传链自动生成，复制后粘贴到 Typora 的自定义命令即可。' : (typora?.message || '请先在下方复制命令并打开 Typora 完成设置。')}
                </p>
              </div>
            </div>
            {typora?.command && (
              <div className="mt-3 space-y-2">
                <div className="break-all rounded-xl bg-slate-950 px-3 py-2 font-mono text-[11px] leading-5 text-slate-200">{typora.command}</div>
                <div className="flex flex-wrap gap-2">
                  <button type="button" disabled={!typora?.command} onClick={() => void copyTyporaCommand()} className="flex items-center gap-1.5 rounded-xl bg-slate-950 px-3 py-2 text-[11px] font-medium text-white disabled:opacity-40">
                    {copiedCommand ? <Check size={12} /> : <ClipboardCopy size={12} />}{copiedCommand ? '命令已复制' : '复制命令并打开 Typora'}
                  </button>
                  <button type="button" disabled={!typora?.command || startingTypora} onClick={() => void startTyporaSetup()} className="flex items-center gap-1.5 rounded-xl border border-indigo-100 bg-white px-3 py-2 text-[11px] font-medium text-indigo-700 disabled:opacity-40">
                    {startingTypora ? <LoaderCircle size={12} className="animate-spin" /> : <ExternalLink size={12} />}复制并打开 Typora
                  </button>
                  <button type="button" onClick={() => void launchTypora()} className="flex items-center gap-1.5 rounded-xl border border-slate-200 bg-white px-3 py-2 text-[11px] font-medium disabled:opacity-40">打开 Typora</button>
                </div>
              </div>
            )}
          </div>
        )}
        {actionError && <div role="alert" className="mt-3 rounded-lg border border-red-100 bg-red-50 px-3 py-2 text-[11px] leading-5 text-red-600">{String(actionError).replace(/^Error:\s*/i, '')}</div>}
        <div className="mt-4 grid grid-cols-4 gap-2 text-[11px] text-slate-500 max-lg:grid-cols-2">
          <div className="rounded-xl bg-white/80 p-3"><div className="font-semibold text-slate-700">1</div><div className="mt-1">点击“复制命令并打开 Typora”（命令会复制到剪贴板）</div></div>
          <div className="rounded-xl bg-white/80 p-3"><div className="font-semibold text-slate-700">2</div><div className="mt-1">Typora → 偏好设置 → 图像</div></div>
          <div className="rounded-xl bg-white/80 p-3"><div className="font-semibold text-slate-700">3</div><div className="mt-1">上传服务选“自定义命令”并粘贴</div></div>
          <div className="rounded-xl bg-white/80 p-3"><div className="font-semibold text-slate-700">4</div><div className="mt-1">点击“验证图片上传选项”</div></div>
        </div>
        <p className="mt-3 text-[11px] leading-5 text-slate-400">之后在 Typora 粘贴、拖入图片，或使用“上传所有本地图片”，都会调用 镜云默认上传链，并执行当前开启的插件。镜云界面不需要保持打开。</p>
      </section>

      <section className="mt-6 grid grid-cols-2 gap-4 max-lg:grid-cols-1">
        <div className="rounded-[24px] border border-violet-100 bg-gradient-to-br from-violet-50/80 via-white to-white p-5">
          <div className="flex items-start justify-between gap-4">
            <div>
              <div className="flex items-center gap-2 text-sm font-semibold text-violet-950"><Keyboard size={17} /> 全局快捷上传</div>
              <p className="mt-1 text-xs leading-6 text-violet-800">不切换窗口：截图复制到剪贴板后按快捷键，Publisher 后台上传并把最终 URL 重新写入剪贴板。</p>
            </div>
            <label className="flex min-h-11 min-w-11 cursor-pointer items-center justify-center gap-2 rounded-lg text-xs font-medium text-slate-600">
              <input
                type="checkbox"
                checked={globalShortcut?.enabled ?? false}
                disabled={shortcutMutation.isPending}
                onChange={(event) => shortcutMutation.mutate(event.target.checked)}
                aria-label="启用全局快捷上传"
                className="size-5"
              />
            </label>
          </div>
          <p className="mt-3 text-[11px] leading-5 text-slate-500">{globalShortcut?.shortcut ? `当前快捷键：${globalShortcut.shortcut}` : '启用后使用默认快捷键把剪贴板图片上传到默认目标。'}</p>
          {shortcutMutation.error && <p role="alert" className="mt-2 text-[11px] leading-5 text-red-600">{String(shortcutMutation.error)}</p>}
        </div>
        <div className="rounded-[24px] border border-emerald-100 bg-gradient-to-br from-emerald-50/80 via-white to-white p-5">
          <div className="flex items-start justify-between gap-4">
            <div>
              <div className="flex items-center gap-2 text-sm font-semibold text-emerald-950"><MousePointerClick size={17} /> Windows 右键上传</div>
              <p className="mt-1 text-xs leading-6 text-emerald-800">安装后可在文件资源管理器里右键图片，直接调用镜云默认上传链。</p>
            </div>
            <button
              onClick={() => void (contextMenu?.installed ? uninstallContextMenuMutation.mutateAsync() : installContextMenuMutation.mutateAsync())}
              disabled={installContextMenuMutation.isPending || uninstallContextMenuMutation.isPending}
              className="rounded-xl border border-emerald-100 bg-white px-3 py-2 text-xs font-medium text-emerald-700 disabled:opacity-40"
            >
              {contextMenu?.installed ? '卸载菜单' : '安装菜单'}
            </button>
          </div>
          <p className="mt-3 text-[11px] leading-5 text-slate-500">{contextMenu?.installed ? '右键菜单已安装。' : '右键菜单尚未安装。'}</p>
        </div>
      </section>
    </>
  )
}

/** integrations-os 插件设置分区：接口与安全（Local HTTP API）。 */
export function SecuritySettingsSection() {
  const queryClient = useQueryClient()
  const localApiGuideUrl = getLocalApiGuideUrl()
  const { data: localApi, error: localApiError, refetch: refreshLocalApi } = useQuery({
    queryKey: ['local-api-integration'],
    queryFn: getLocalApiInfo,
    refetchOnWindowFocus: false,
  })
  const [copiedApiToken, setCopiedApiToken] = useState(false)
  const [copiedApiExample, setCopiedApiExample] = useState(false)
  const regenerateApiTokenMutation = useMutation({
    mutationFn: regenerateLocalApiToken,
    onSuccess: (info) => queryClient.setQueryData(['local-api-integration'], info),
  })

  async function copyApiToken() {
    if (!localApi?.token) return
    try {
      await copyText(localApi.token)
      setCopiedApiToken(true)
      window.setTimeout(() => setCopiedApiToken(false), 1400)
    } catch {
      // 复制失败不展示 token 原文
    }
  }
  async function copyApiExample() {
    if (!localApi?.token) return
    const command = `curl.exe -X POST "${localApi.pathUploadEndpoint}" -H "Authorization: Bearer ${localApi.token}" -H "Content-Type: application/json" -d "{\"paths\":[\"C:/path/image.png\"]}"`
    try {
      await copyText(command)
      setCopiedApiExample(true)
      window.setTimeout(() => setCopiedApiExample(false), 1400)
    } catch {
      // 复制失败不展示 token 原文
    }
  }
  async function regenerateApiToken() {
    await regenerateApiTokenMutation.mutateAsync()
    await refreshLocalApi()
  }

  return (
    <>
      <section className="mt-6 rounded-[24px] border border-sky-100 bg-gradient-to-br from-sky-50/80 via-white to-white p-5">
        <div className="flex flex-wrap items-start justify-between gap-4">
          <div>
            <div className="flex items-center gap-2 text-sm font-semibold text-sky-950"><Network size={17} /> Local HTTP API</div>
            <p className="mt-1 max-w-2xl text-xs leading-6 text-sky-800">给 ShareX、脚本、Obsidian 插件和未来 Agent 使用的本机上传入口。它复用与 Typora 相同的默认 Workflow、插件和多云策略，不维护第二套上传逻辑。</p>
            {localApiGuideUrl && (
              <button type="button" onClick={() => openExternalUrlOrReport(localApiGuideUrl)} className="mt-2 inline-flex items-center gap-1 text-[11px] font-medium text-sky-700 hover:text-sky-900">
                完整调用教程与状态码 <ExternalLink size={11} />
              </button>
            )}
          </div>
          <div className={`rounded-full px-3 py-1 text-[11px] font-medium ${!localApi ? 'bg-slate-100 text-slate-500' : localApi.running ? 'bg-emerald-100 text-emerald-700' : 'bg-amber-100 text-amber-700'}`}>{!localApi ? (localApiError ? '状态读取失败' : '正在检查服务…') : localApi.running ? '127.0.0.1 服务运行中' : '服务未监听'}</div>
        </div>

        <div className="mt-4 grid grid-cols-[1fr_auto] gap-2 max-md:grid-cols-1">
          <div className="rounded-2xl border border-slate-200 bg-white p-4">
            <div className="text-[11px] font-medium text-slate-500">Base URL</div>
            <div className="mt-1 font-mono text-xs text-slate-800">{localApi ? localApi.baseUrl : localApiError ? '读取失败' : '正在读取本机服务信息…'}</div>
            <div className="mt-3 text-[11px] font-medium text-slate-500">Bearer Token</div>
            <div className="mt-1 break-all rounded-xl bg-slate-950 px-3 py-2 font-mono text-[11px] text-slate-200">{localApi?.token ? '••••••••••••••••••••••••••••••••' : localApiError ? 'Token 读取失败' : '正在读取系统凭据库…'}</div>
          </div>
          <div className="flex min-w-44 flex-col gap-2">
            <button disabled={!localApi?.token} onClick={() => void copyApiToken()} className="flex items-center justify-center gap-2 rounded-xl bg-slate-950 px-4 py-2.5 text-xs font-medium text-white disabled:opacity-40">{copiedApiToken ? <Check size={14} /> : <ClipboardCopy size={14} />}{copiedApiToken ? 'Token 已复制' : '复制 Token'}</button>
            <button disabled={!localApi?.token} onClick={() => void copyApiExample()} className="flex items-center justify-center gap-2 rounded-xl border border-slate-200 bg-white px-4 py-2.5 text-xs font-medium disabled:opacity-40">{copiedApiExample ? <Check size={14} /> : <ClipboardCopy size={14} />}{copiedApiExample ? '示例已复制' : '复制调用示例'}</button>
            <button disabled={regenerateApiTokenMutation.isPending} onClick={() => void regenerateApiToken()} className="flex items-center justify-center gap-2 rounded-xl border border-rose-100 bg-rose-50 px-4 py-2.5 text-xs font-medium text-rose-700 disabled:opacity-40"><RotateCcw size={14} />重置 Token</button>
          </div>
        </div>

        <div className="mt-4 grid grid-cols-2 gap-3 max-md:grid-cols-1">
          <div className="rounded-2xl border border-slate-200 bg-white p-4"><div className="text-xs font-medium text-slate-700">POST /v1/upload</div><div className="mt-1 text-[11px] leading-5 text-slate-400">直接发送图片二进制，并添加 <span className="font-mono">X-Publisher-Filename</span>。适合 ShareX、自定义脚本。</div></div>
          <div className="rounded-2xl border border-slate-200 bg-white p-4"><div className="text-xs font-medium text-slate-700">POST /v1/upload-paths</div><div className="mt-1 text-[11px] leading-5 text-slate-400">JSON 提交本机图片路径数组。适合编辑器、自动化脚本和批量工具。</div></div>
        </div>
        <div className="mt-3 flex items-start gap-2 rounded-xl bg-sky-50 px-3 py-2 text-[11px] leading-5 text-sky-800"><Shield size={14} className="mt-0.5 shrink-0" />{localApi?.securityNote || '仅监听 127.0.0.1，上传必须携带本机 Token。'}</div>
      </section>

      <div className="mt-6 rounded-[24px] border border-slate-200 bg-slate-50/70 p-5">
        <div className="flex items-center gap-2 text-sm font-medium"><Shield size={16} /> 安全说明</div>
        <p className="mt-2 text-xs leading-6 text-slate-500">Token 与 Secret 仍然保存在系统凭据库，Typora 命令本身不包含 Token。Typora 只把本地图片路径交给 Publisher，Publisher 再读取同一套上传配置、插件开关和凭据完成上传。</p>
      </div>
    </>
  )
}
