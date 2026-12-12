import { useState } from 'react'
import { R2GuidedFields } from './R2GuidedFields'
import { Field, blank, defaultObjectEndpoint, insecureHttp, invalidPublicBaseUrl, notHttp, usePanelBridge, providerNames } from './SetupShared'
import type { SetupForm, SetupPanelProps } from '../plugin-ui/types'
import { validateR2Setup } from '../lib/r2Diagnostics'
import type { CreateS3StorageInput } from '../types'

/** 内核兜底面板：Cloudflare R2 四步向导。R2 的富诊断由外壳渲染，这里只渲染字段与校验。 */
export function R2SetupPanel({ restoreProfile, submit, reportMissing, registerSubmit, failure }: SetupPanelProps) {
  const [step, setStep] = useState<0 | 1 | 2 | 3>(0)
  const [restoreConfirmed, setRestoreConfirmed] = useState(false)
  const [form, setForm] = useState<CreateS3StorageInput>({
    providerKey: 'r2',
    name: restoreProfile?.name ?? providerNames.r2,
    bucket: restoreProfile?.bucket ?? '',
    region: restoreProfile?.region ?? 'auto',
    accessKeyId: '',
    secretAccessKey: '',
    publicBaseUrl: '',
    accessMode: restoreProfile?.accessMode === 'private_requested' ? 'private_requested' : 'public',
    accountId: '',
    endpoint: '',
    root: restoreProfile?.root ?? '',
  })
  const set = (key: keyof CreateS3StorageInput, value: string) =>
    setForm((current) => ({ ...current, [key]: value }))

  const issues = validateR2Setup({
    name: form.name,
    bucket: form.bucket,
    accountId: form.accountId ?? '',
    region: form.region ?? 'auto',
    accessMode: form.accessMode ?? 'public',
    publicBaseUrl: form.publicBaseUrl ?? '',
    accessKeyId: form.accessKeyId,
    secretAccessKey: form.secretAccessKey,
  })
  const missing = issues.map((issue) => issue.message)
  const run = () => {
    if (step !== 3 || missing.length) return
    submit({ kind: 's3', ...form } satisfies SetupForm)
  }
  usePanelBridge({ missing, run, reportMissing, registerSubmit })

  return (
    <R2GuidedFields
      form={form}
      setField={set}
      issues={issues}
      step={step}
      setStep={setStep}
      restoreChoicePending={Boolean(restoreProfile?.accessMode === 'unknown' && !restoreConfirmed)}
      confirmMode={(accessMode) => {
        setRestoreConfirmed(true)
        setForm((current) => ({ ...current, accessMode, publicBaseUrl: accessMode === 'private_requested' ? '' : current.publicBaseUrl }))
      }}
    />
  )
}

/** 内核兜底面板：S3 Compatible（S3 兼容发布兜底，留内核）。 */
export function S3SetupPanel({ restoreProfile, submit, reportMissing, registerSubmit }: SetupPanelProps) {
  const [modeConfirmed, setModeConfirmed] = useState(false)
  const [form, setForm] = useState<CreateS3StorageInput>({
    providerKey: 's3',
    name: restoreProfile?.name ?? 'S3 Storage',
    bucket: restoreProfile?.bucket ?? '',
    region: restoreProfile?.region ?? 'us-east-1',
    accessKeyId: '',
    secretAccessKey: '',
    publicBaseUrl: '',
    accessMode: restoreProfile?.accessMode === 'private_requested' ? 'private_requested' : 'public',
    accountId: '',
    endpoint: '',
    root: restoreProfile?.root ?? '',
  })
  const set = (key: keyof CreateS3StorageInput, value: string) =>
    setForm((current) => ({ ...current, [key]: value }))

  const missing: string[] = []
  if (restoreProfile && restoreProfile.accessMode === 'unknown' && !modeConfirmed) {
    missing.push('请明确选择公开发布或私有存储目标')
  }
  if (blank(form.name)) missing.push('显示名称')
  if (blank(form.bucket)) missing.push('Bucket')
  if (blank(form.accessKeyId)) missing.push('Access Key ID')
  if (blank(form.secretAccessKey)) missing.push('Secret Access Key')
  if (form.accessMode === 'private_requested' && !blank(form.publicBaseUrl)) missing.push('私有模式必须清空公开访问域名')
  if (form.accessMode !== 'private_requested') {
    if (blank(form.publicBaseUrl)) missing.push('公开模式必须填写公开访问域名')
    else if (invalidPublicBaseUrl(form.publicBaseUrl)) missing.push('公开访问域名必须是 http/https URL，不能包含查询参数或片段')
  }
  if (notHttp(form.endpoint) || insecureHttp(form.endpoint)) missing.push('Endpoint（需 https，或本机 http://127.0.0.1）')

  const run = () => {
    if (missing.length) return
    submit({ kind: 's3', ...form } satisfies SetupForm)
  }
  usePanelBridge({ missing, run, reportMissing, registerSubmit })

  return (
    <div className="mt-6 grid grid-cols-1 gap-4 sm:grid-cols-2">
      <Field label="显示名称" value={form.name} onChange={(value) => set('name', value)} />
      <Field label="Bucket" value={form.bucket} onChange={(value) => set('bucket', value)} placeholder="images" />
      <Field label="Endpoint" value={form.endpoint || ''} onChange={(value) => set('endpoint', value)} placeholder="https://s3.example.com" />
      <Field label="Region" value={form.region || ''} onChange={(value) => set('region', value)} placeholder="us-east-1" />
      <Field label="Access Key ID" value={form.accessKeyId} onChange={(value) => set('accessKeyId', value)} />
      <Field label="Secret Access Key" type="password" value={form.secretAccessKey} onChange={(value) => set('secretAccessKey', value)} />
      <Field label="资源目录（可选）" value={form.root || ''} onChange={(value) => set('root', value)} placeholder="assets" />
      <div className="sm:col-span-2">
        <div className="mb-2 text-xs font-medium text-slate-600">此 S3 存储的发布用途</div>
        <div className="grid grid-cols-2 gap-2">
          <button type="button" onClick={() => { setModeConfirmed(true); setForm((current) => ({ ...current, accessMode: 'public' })) }} aria-pressed={form.accessMode !== 'private_requested'} className={`rounded-xl border px-3 py-2.5 text-xs ${form.accessMode !== 'private_requested' ? 'border-indigo-300 bg-indigo-50 text-indigo-900' : 'border-slate-200 text-slate-600'}`}>公开发布</button>
          <button type="button" onClick={() => { setModeConfirmed(true); setForm((current) => ({ ...current, accessMode: 'private_requested', publicBaseUrl: '' })) }} aria-pressed={form.accessMode === 'private_requested'} className={`rounded-xl border px-3 py-2.5 text-xs ${form.accessMode === 'private_requested' ? 'border-indigo-300 bg-indigo-50 text-indigo-900' : 'border-slate-200 text-slate-600'}`}>私有存储目标</button>
        </div>
        {form.accessMode === 'private_requested' && <p className="mt-2 text-xs leading-5 text-amber-700">仅请求以不生成公开 URL 的方式上传；镜云不会修改服务商的 Bucket ACL、公开域名或 CDN。请在云服务控制台关闭所有公开入口，并在最终验收时验证匿名读取被拒绝。S3 兼容签名实现可能不同；生成的临时链接属于持有者可访问的敏感凭据。</p>}
      </div>
      {form.accessMode !== 'private_requested' && (
        <div className="sm:col-span-2">
          <Field label="公开访问域名（发布到该云端时必填）" value={form.publicBaseUrl || ''} onChange={(value) => set('publicBaseUrl', value)} placeholder="https://img.example.com" />
          <p className="mt-1.5 text-[11px] text-slate-400">用于生成别人可以直接打开的 URL。</p>
        </div>
      )}
    </div>
  )
}
