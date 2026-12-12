import { useEffect, useState } from 'react'
import { CheckCircle2, ExternalLink } from 'lucide-react'
import type { SetupForm, SetupPanelProps } from '../plugin-ui/types'
import type { PortableStorageProfile } from '../lib/desktop'
import type {
  CreateRepositoryStorageInput,
  SupportedProviderKey,
} from '../types'

/** provider 显示名——外壳标题与各面板初值的单一来源。 */
export const providerNames: Record<SupportedProviderKey, string> = {
  r2: 'Cloudflare R2',
  s3: 'S3 Compatible',
  oss: '阿里云 OSS',
  cos: '腾讯云 COS',
  github: 'GitHub',
  gitee: 'Gitee',
  webdav: 'WebDAV',
}

/** OSS/COS 常用默认 Endpoint。 */
export function defaultObjectEndpoint(provider: 'oss' | 'cos') {
  return provider === 'oss'
    ? 'https://oss-cn-hangzhou.aliyuncs.com'
    : 'https://cos.ap-guangzhou.myqcloud.com'
}

/** 基础输入字段。 */
export function Field({
  label, value, onChange, placeholder, type = 'text',
}: {
  label: string
  value: string
  onChange: (value: string) => void
  placeholder?: string
  type?: string
}) {
  return (
    <label className="block">
      <span className="mb-1.5 block text-xs font-medium text-slate-600">{label}</span>
      <input
        type={type}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        placeholder={placeholder}
        className="h-10 w-full rounded-xl border border-slate-200 px-3 text-sm outline-none transition focus:border-slate-400"
      />
    </label>
  )
}

export const blank = (value: string | undefined | null) => !value || !value.trim()
export const notHttp = (value: string | undefined | null) => !/^https?:\/\//i.test((value ?? '').trim())

/** 公开域名形状校验（对齐 Rust normalize_public_base_url，只验形状不验可达性）。 */
export function invalidPublicBaseUrl(value: string | undefined | null) {
  try {
    const url = new URL((value ?? '').trim())
    return !['http:', 'https:'].includes(url.protocol) || !url.hostname || url.href.includes('?') || url.href.includes('#')
  } catch {
    return true
  }
}

/** 非本机明文 HTTP 判定（对齐 plugin_runtime::require_https_or_loopback）。 */
export function insecureHttp(value: string | undefined | null) {
  const raw = (value ?? '').trim().toLowerCase()
  if (!raw.startsWith('http://')) return false
  let host = ''
  try {
    host = new URL(raw).hostname
  } catch {
    return false
  }
  return !(host === 'localhost' || host === '127.0.0.1' || host === '[::1]')
}

/** 迁移重连横幅。 */
export function RestoreBanner() {
  return (
    <div className="mt-4 rounded-xl border border-amber-200 bg-amber-50 px-4 py-3 text-xs leading-6 text-amber-900">
      <strong>迁移重连模式：</strong>已预填清单中的非敏感字段，云端 Endpoint、公开域名、账户 ID 与所有凭据必须重新确认。
      测试成功后只会<strong>新增一条连接</strong>，不会覆盖同名存储，也不会恢复图片索引或工作流。
    </div>
  )
}

/** 提交失败错误条（有富诊断的交由诊断块渲染）。 */
export function SetupErrorBar({
  failure, restoreProfile,
}: {
  failure: { message: string; diagnosis: unknown } | null
  restoreProfile: PortableStorageProfile | null
}) {
  if (!failure || failure.diagnosis) return null
  return (
    <div role="alert" className="mt-4 rounded-xl border border-red-100 bg-red-50 px-3 py-2.5 text-xs leading-5 text-red-600">
      {restoreProfile
        ? failure.message.includes('RESTORE_CONFLICT')
          ? '发现同名连接或相同目标。请先到存储管理核对；不会重复创建或覆盖。'
          : '重新连接失败，请核对 Endpoint、公开访问方式及本机输入的凭据。'
        : failure.message.replace(/^Error:\s*/i, '')}
    </div>
  )
}

/** 面板内部的公共 hook：把 missingFields 上报外壳，并把本地 submit 注册给外壳。 */
export function usePanelBridge({
  missing, run, reportMissing, registerSubmit,
}: {
  missing: string[]
  run: () => void
  reportMissing: (fields: string[]) => void
  registerSubmit: (fn: (() => void) | null) => void
}) {
  useEffect(() => reportMissing(missing), [missing.join('|'), reportMissing])
  useEffect(() => {
    registerSubmit(run)
    return () => registerSubmit(null)
  }, [registerSubmit, run])
}

/** GitHub/Gitee 仓库面板共用实现：Token 帮助块按 provider 门控。 */
export function RepositorySetupPanel({ provider, restoreProfile, submit, reportMissing, registerSubmit }: SetupPanelProps & { provider: 'github' | 'gitee' }) {
  const [form, setForm] = useState<CreateRepositoryStorageInput>({
    providerKey: provider,
    name: restoreProfile?.name ?? providerNames[provider],
    owner: restoreProfile?.owner ?? '',
    repo: restoreProfile?.repo ?? '',
    branch: restoreProfile?.branch ?? 'main',
    root: restoreProfile?.root ?? 'assets',
    publicBaseUrl: '',
    token: '',
  })
  const [tokenStatus, setTokenStatus] = useState<string | null>(null)
  const set = (key: keyof CreateRepositoryStorageInput, value: string) =>
    setForm((current) => ({ ...current, [key]: value }))

  const missing: string[] = []
  if (blank(form.name)) missing.push('显示名称')
  if (blank(form.owner)) missing.push('Owner')
  if (blank(form.repo)) missing.push('仓库名')
  if (blank(form.branch)) missing.push('分支')
  if (blank(form.token)) missing.push('访问令牌')
  if (!blank(form.publicBaseUrl) && invalidPublicBaseUrl(form.publicBaseUrl)) {
    missing.push('自定义公开域名必须是 http/https URL，不能包含查询参数或片段')
  }

  const run = () => {
    if (missing.length) return
    submit({ kind: 'repository', ...form } satisfies SetupForm)
  }
  usePanelBridge({ missing, run, reportMissing, registerSubmit })

  async function openGitHubTokenPage() {
    const url = 'https://github.com/settings/personal-access-tokens/new'
    setTokenStatus('正在打开 GitHub Token 页面…')
    try {
      const { openExternalUrl, copyText } = await import('../lib/desktop')
      try {
        await openExternalUrl(url)
        setTokenStatus('已请求打开浏览器。创建 Token 后回到这里粘贴；权限请选择 Contents: Read and write。')
      } catch {
        await copyText(url)
        setTokenStatus('未能自动打开浏览器，Token 创建地址已复制到剪贴板。')
      }
    } catch (error) {
      setTokenStatus(`无法打开 GitHub：${String(error)}`)
    }
  }

  return (
    <div className="mt-6 grid grid-cols-1 gap-4 sm:grid-cols-2">
      <Field label="显示名称" value={form.name} onChange={(value) => set('name', value)} />
      <Field label="用户名 / Owner" value={form.owner} onChange={(value) => set('owner', value)} placeholder="username" />
      <Field label="仓库名" value={form.repo} onChange={(value) => set('repo', value)} placeholder="images" />
      <Field label="分支" value={form.branch} onChange={(value) => set('branch', value)} placeholder="main" />
      <Field label="资源目录" value={form.root || ''} onChange={(value) => set('root', value)} placeholder="assets" />
      <div>
        <Field label="访问令牌" type="password" value={form.token} onChange={(value) => set('token', value)} placeholder={provider === 'github' ? 'github_pat_... / ghp_...' : 'Access Token'} />
        {provider === 'github' && (
          <div className="mt-1.5">
            <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] leading-5 text-slate-400">
              <span>Personal Access Token，不是 SSH 密钥、SSH 指纹或 GitHub 密码。</span>
              <button type="button" onClick={() => void openGitHubTokenPage()} className="inline-flex items-center gap-1 font-medium text-slate-700 hover:text-slate-950">
                创建 Token <ExternalLink size={11} />
              </button>
            </div>
            {tokenStatus && (
              <div className={`mt-2 flex items-start gap-2 rounded-lg px-2.5 py-2 text-[11px] leading-5 ${tokenStatus.startsWith('无法') ? 'bg-red-50 text-red-600' : 'bg-emerald-50 text-emerald-700'}`}>
                <CheckCircle2 size={12} className="mt-1 shrink-0" />{tokenStatus}
              </div>
            )}
          </div>
        )}
      </div>
      <div className="sm:col-span-2">
        <Field label="自定义公开域名（可选）" value={form.publicBaseUrl || ''} onChange={(value) => set('publicBaseUrl', value)} placeholder="https://img.example.com" />
        <p className="mt-1.5 text-[11px] leading-5 text-slate-400">公开仓库可留空并使用 Raw 地址；私有仓库若要给别人访问，请填写公开代理/CDN 地址。</p>
      </div>
    </div>
  )
}
