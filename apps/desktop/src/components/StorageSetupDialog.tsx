import { useCallback, useEffect, useRef, useState } from 'react'
import { BookOpen, Cloud, ExternalLink, GitBranch, GitFork, HardDrive, LoaderCircle, Server, X } from 'lucide-react'
import { useMutation, useQueryClient } from '@tanstack/react-query'
import {
  createObjectStorage,
  createRepositoryStorage,
  createS3Storage,
  createWebDavStorage,
  getProviderGuideUrl,
  listStorages,
  openExternalUrlOrReport,
} from '../lib/desktop'
import type { PortableStorageProfile } from '../lib/desktop'
import { portableReconnectConflict } from '../lib/portableReconnect'
import { confirmAction, useConfirmStore } from '../store/useConfirmStore'
import { notifyError } from '../store/useToastStore'
import { workflowQueryKeys } from '../features/workflows/queryKeys'
import { diagnoseR2Failure } from '../lib/r2Diagnostics'
import { resolveSetupPanel } from '../plugin-ui/registry'
import type { SetupFailure, SetupForm } from '../plugin-ui/types'
import { providerNames, RestoreBanner, SetupErrorBar } from './SetupShared'
import type { CreateObjectStorageInput, CreateRepositoryStorageInput, CreateS3StorageInput, CreateWebDavStorageInput, SupportedProviderKey, StorageView } from '../types'

const SETUP_IDS: Record<SupportedProviderKey, string> = {
  r2: 'setup.r2',
  s3: 'setup.s3',
  oss: 'setup.oss',
  cos: 'setup.cos',
  github: 'setup.github',
  gitee: 'setup.gitee',
  webdav: 'setup.webdav',
}

const providerIcons: Record<SupportedProviderKey, typeof Cloud> = {
  r2: Cloud,
  s3: Server,
  oss: Cloud,
  cos: Cloud,
  github: GitFork,
  gitee: GitBranch,
  webdav: HardDrive,
}

/** 云端配置弹窗外壳：chrome + mutation/确认流/焦点管理；表单字段由插件面板经 registry 注入。
 *  内核 r2/s3 面板寄宿在 kernelSetupPanels.tsx，由内核侧注册（见 registry 的 kernel setup 条目）。 */
export function StorageSetupDialog({
  provider,
  onClose,
  restoreProfile,
  onCreated,
}: {
  provider: SupportedProviderKey
  onClose: () => void
  restoreProfile?: PortableStorageProfile
  onCreated?: (created: StorageView) => void
}) {
  const queryClient = useQueryClient()
  const dialogRef = useRef<HTMLElement>(null)
  const panelRunRef = useRef<(() => void) | null>(null)
  const submitGuard = useRef(false)
  const [submitBusy, setSubmitBusy] = useState(false)
  const [missing, setMissing] = useState<string[]>([])
  const [pendingForm, setPendingForm] = useState<SetupForm | null>(null)
  const [failure, setFailure] = useState<SetupFailure | null>(null)

  const Icon = providerIcons[provider]
  const setupId = SETUP_IDS[provider]
  const panel = resolveSetupPanel(setupId)
  const Panel = panel?.component
  const guideUrl = getProviderGuideUrl(provider)
  const isR2 = provider === 'r2'
  const r2Failure = isR2 && failure?.diagnosis ? failure.diagnosis : null
  const r2ErrorRef = useRef<HTMLElement>(null)

  const mutation = useMutation({
    mutationFn: async (form: SetupForm) => {
      if (restoreProfile) {
        const current = await listStorages()
        const candidate: PortableStorageProfile = {
          ...restoreProfile,
          name: 'name' in form ? form.name : restoreProfile.name,
          bucket: form.kind === 's3' || form.kind === 'object' ? form.bucket : undefined,
          owner: form.kind === 'repository' ? form.owner : undefined,
          repo: form.kind === 'repository' ? form.repo : undefined,
          branch: form.kind === 'repository' ? form.branch : undefined,
        }
        if (portableReconnectConflict(candidate, current)) throw new Error('RESTORE_CONFLICT')
      }
      if (form.kind === 'repository') return createRepositoryStorage({ ...form, restoreGuard: Boolean(restoreProfile) })
      if (form.kind === 's3') return createS3Storage({ ...form, restoreGuard: Boolean(restoreProfile) })
      if (form.kind === 'object') return createObjectStorage({ ...form, restoreGuard: Boolean(restoreProfile) })
      return createWebDavStorage({ ...form, restoreGuard: Boolean(restoreProfile) })
    },
    onSuccess: async (created) => {
      await queryClient.invalidateQueries({ queryKey: ['storages'] })
      await queryClient.invalidateQueries({ queryKey: ['default-publish-target'] })
      await queryClient.invalidateQueries({ queryKey: workflowQueryKeys.workflows })
      onCreated?.(created)
      onClose()
    },
    // 定义 onError 抑制 main.tsx 的全局 raw-error toast（避免 R2 错误泄露敏感信息）。
    onError: (error) => {
      const message = String(error)
      setFailure({ message, diagnosis: isR2 ? diagnoseR2Failure(error) : null })
      if (isR2) return
      if (restoreProfile) notifyError('重新连接失败，请核对配置及本机输入的凭据；诊断信息未包含服务商原始响应。')
      else notifyError(`操作失败：${message}`)
    },
  })

  const requestClose = useCallback(() => {
    if (submitGuard.current || mutation.isPending) return
    onClose()
  }, [mutation.isPending, onClose])

  const registerSubmit = useCallback((run: (() => void) | null) => { panelRunRef.current = run }, [])
  const reportMissing = useCallback((fields: string[]) => setMissing(fields), [])

  /** 外壳提交按钮：先让面板把最新表单交出（面板 submit 会把 form 存到外壳），再执行确认流与 mutation。 */
  async function submitStorage() {
    if (submitGuard.current || mutation.isPending || missing.length) return
    const form = pendingForm
    if (!form) return
    if (isR2) {
      const accepted = await confirmAction({
        title: '确认 R2 远端写入测试并保存',
        detail: '当前后端会向目标 Bucket 写入一个独立的临时测试对象、检查元数据，再尝试删除。如果网络中断或清理失败，可能留下临时对象。不是只读测试；请确认你对这个 Bucket 拥有操作权限。此操作不改变 Bucket 公共访问设置，也不能证明它已经私有。' + (restoreProfile ? ' 迁移模式只新增连接，不覆盖旧记录。' : ''),
        confirmLabel: '授权临时写入测试',
        danger: false,
      })
      if (!accepted) return
    } else if (restoreProfile) {
      const accepted = await confirmAction({
        title: '确认新增连接配置',
        detail: `将以“${'name' in form ? form.name : ''}”新建一条 ${providerNames[provider]} 连接。将先测试新凭据；不会覆盖或关联旧资源记录、图片、工作流和现有存储。`,
        confirmLabel: '确认测试并新建',
        danger: false,
      })
      if (!accepted) return
    }
    submitGuard.current = true
    setSubmitBusy(true)
    try {
      await mutation.mutateAsync(form)
    } catch {
      // mutation 已呈现错误
    } finally {
      submitGuard.current = false
      setSubmitBusy(false)
    }
  }

  // 面板调用 submit(form) 时不直接跑 mutation，而是先记录表单并触发确认流；
  // 这里用一个「待提交」state + useEffect 驱动，避免面板与外壳相互持有引用。
  const panelSubmit = useCallback((form: SetupForm) => {
    setPendingForm(form)
  }, [])

  useEffect(() => {
    if (!pendingForm) return
    void submitStorage()
    setPendingForm(null)
    // submitStorage 依赖 mutation.isPending 等，这里只在表单到位时触发一次
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pendingForm])

  useEffect(() => {
    const dialog = dialogRef.current
    if (!dialog) return
    const previous = document.activeElement instanceof HTMLElement ? document.activeElement : null
    dialog.querySelector<HTMLElement>('input, button:not([disabled])')?.focus({ preventScroll: true })
    function handleKeyDown(event: KeyboardEvent) {
      if (useConfirmStore.getState().request || !dialogRef.current) return
      if (event.key === 'Escape') {
        event.preventDefault()
        event.stopPropagation()
        if (!submitGuard.current) onClose()
      } else if (event.key === 'Tab') {
        const enabled = Array.from(dialogRef.current.querySelectorAll<HTMLElement>(
          'button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])',
        )).filter((node) => node.getClientRects().length > 0)
        if (!enabled.length) return
        const first = enabled[0], last = enabled[enabled.length - 1]
        if (event.shiftKey && (document.activeElement === first || !dialogRef.current.contains(document.activeElement))) {
          event.preventDefault()
          last.focus()
        } else if (!event.shiftKey && (document.activeElement === last || !dialogRef.current.contains(document.activeElement))) {
          event.preventDefault()
          first.focus()
        }
      }
    }
    window.addEventListener('keydown', handleKeyDown)
    return () => {
      window.removeEventListener('keydown', handleKeyDown)
      if (previous?.isConnected) previous.focus({ preventScroll: true })
    }
  }, [onClose])

  useEffect(() => {
    if (!isR2 || !mutation.error || !r2ErrorRef.current) return
    r2ErrorRef.current.scrollIntoView({ block: 'nearest', behavior: 'auto' })
    r2ErrorRef.current.focus({ preventScroll: true })
  }, [isR2, mutation.error])

  return (
    <div className="fixed inset-0 z-[70] grid place-items-center bg-slate-950/25 p-3 backdrop-blur-sm sm:p-6" onMouseDown={requestClose}>
      <section ref={dialogRef} role={isR2 ? 'dialog' : undefined} aria-modal={isR2 ? true : undefined} aria-labelledby={isR2 ? 'r2-dialog-title' : undefined} onMouseDown={(event) => event.stopPropagation()} className="max-h-[92vh] w-full max-w-[760px] overflow-auto rounded-[24px] border border-white bg-white p-4 shadow-[0_30px_100px_rgba(15,23,42,.22)] sm:rounded-[28px] sm:p-6">
        <div className="flex items-start gap-4">
          <div className="grid size-11 place-items-center rounded-2xl bg-slate-100"><Icon size={19} /></div>
          <div>
            <h2 id={isR2 ? 'r2-dialog-title' : undefined} className="text-lg font-semibold">连接 {providerNames[provider]}</h2>
            <p className="mt-1 text-xs text-slate-400">
              {provider === 'github' || provider === 'gitee'
                ? '仓库、分支与 Token 即可开始。公开仓库默认生成 Raw URL。'
                : provider === 'webdav'
                  ? '填写 WebDAV 地址与账号，并指定一个可公开访问的基础 URL。'
                  : '先填平台控制台能直接找到的字段；Endpoint 已提供常用默认值。'}
            </p>
          </div>
          <div className="ml-auto flex items-center gap-1.5">
            {guideUrl ? (
              <button type="button" onClick={() => openExternalUrlOrReport(guideUrl)} className="flex items-center gap-1.5 rounded-xl px-3 py-2 text-xs font-medium text-slate-600 transition hover:bg-slate-100">
                <BookOpen size={14} /> 配置教程 <ExternalLink size={11} />
              </button>
            ) : <span data-guide-unavailable className="text-[11px] text-slate-400">在线教程地址未配置</span>}
            <button onClick={requestClose} className="rounded-full p-2 text-slate-400 hover:bg-slate-100" aria-label="关闭"><X size={18} /></button>
          </div>
        </div>

        {restoreProfile && <RestoreBanner />}

        {Panel ? (
          <Panel
            restoreProfile={restoreProfile ?? null}
            failure={failure}
            submit={panelSubmit}
            reportMissing={reportMissing}
            registerSubmit={registerSubmit}
            close={requestClose}
          />
        ) : (
          <div role="status" className="mt-6 rounded-xl border border-amber-200 bg-amber-50 px-4 py-3 text-xs text-amber-900">
            该云端类型的配置面板未注册（插件可能已禁用）。
          </div>
        )}

        {r2Failure && (
          <section ref={r2ErrorRef} tabIndex={-1} aria-label="R2 连接诊断" role="alert" className="mt-4 rounded-xl border border-red-200 bg-red-50 px-4 py-3 text-xs leading-6 text-red-800">
            <h3 className="font-semibold">{r2Failure.title}</h3>
            <p className="mt-1">以下是排查方向，尚未证实根因。原始错误可能包含敏感信息，不在此显示。</p>
            <ul className="mt-2 list-inside list-disc">{r2Failure.checks.map((check) => <li key={check}>{check}</li>)}</ul>
          </section>
        )}
        <SetupErrorBar failure={failure} restoreProfile={restoreProfile ?? null} />

        <div className="mt-6 flex flex-wrap items-center justify-between gap-3">
          {missing.length > 0 ? (
            <div className="rounded-xl border border-amber-200 bg-amber-50 px-3 py-2 text-[11px] leading-5 text-amber-700">还需填写：{missing.join('、')}</div>
          ) : <span />}
          <div className="flex gap-2">
            <button disabled={submitBusy || mutation.isPending} onClick={requestClose} className="rounded-xl border border-slate-200 px-4 py-2.5 text-sm disabled:opacity-50">取消</button>
            <button
              disabled={submitBusy || mutation.isPending || missing.length > 0 || !Panel}
              onClick={() => { panelRunRef.current?.(); }}
              className="flex items-center gap-2 rounded-xl bg-slate-950 px-4 py-2.5 text-sm font-medium text-white disabled:opacity-50"
            >
              {mutation.isPending && <LoaderCircle size={15} className="animate-spin" />}
              {isR2 ? '授权测试并保存' : restoreProfile ? '测试并新增连接' : '测试并保存'}
            </button>
          </div>
        </div>
      </section>
    </div>
  )
}
