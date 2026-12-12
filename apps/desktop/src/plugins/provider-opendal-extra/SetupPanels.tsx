import { useState } from 'react'
import { Field, blank, defaultObjectEndpoint, insecureHttp, invalidPublicBaseUrl, notHttp, usePanelBridge } from '../../components/SetupShared'
import type { SetupForm, SetupPanelProps } from '../../plugin-ui/types'
import type { CreateObjectStorageInput, CreateWebDavStorageInput } from '../../types'

/** OSS/COS 对象存储面板（provider-opendal-extra 插件贡献）。 */
export function ObjectSetupPanel({ provider, restoreProfile, submit, reportMissing, registerSubmit }: SetupPanelProps & { provider: 'oss' | 'cos' }) {
  const [form, setForm] = useState<CreateObjectStorageInput>({
    providerKey: provider,
    name: restoreProfile?.name ?? (provider === 'oss' ? '阿里云 OSS' : '腾讯云 COS'),
    endpoint: restoreProfile ? '' : defaultObjectEndpoint(provider),
    bucket: restoreProfile?.bucket ?? '',
    root: restoreProfile?.root ?? '',
    publicBaseUrl: '',
    accessKeyId: '',
    secretAccessKey: '',
  })
  const set = (key: keyof CreateObjectStorageInput, value: string) =>
    setForm((current) => ({ ...current, [key]: value }))

  const missing: string[] = []
  if (blank(form.name)) missing.push('显示名称')
  if (blank(form.bucket)) missing.push('Bucket')
  if (blank(form.accessKeyId)) missing.push('Access Key ID')
  if (blank(form.secretAccessKey)) missing.push('Secret Access Key')
  if (notHttp(form.endpoint) || insecureHttp(form.endpoint)) missing.push('Endpoint（需 https，或本机 http://127.0.0.1）')
  if (blank(form.publicBaseUrl)) missing.push('公开访问域名')
  else if (invalidPublicBaseUrl(form.publicBaseUrl)) missing.push('公开访问域名必须是 http/https URL，不能包含查询参数或片段')

  const run = () => { if (!missing.length) submit({ kind: 'object', ...form } satisfies SetupForm) }
  usePanelBridge({ missing, run, reportMissing, registerSubmit })

  return (
    <div className="mt-6 grid grid-cols-1 gap-4 sm:grid-cols-2">
      <Field label="显示名称" value={form.name} onChange={(value) => set('name', value)} />
      <Field label="Bucket" value={form.bucket} onChange={(value) => set('bucket', value)} placeholder="images" />
      <div className="sm:col-span-2"><Field label="Endpoint" value={form.endpoint} onChange={(value) => set('endpoint', value)} placeholder={defaultObjectEndpoint(provider)} /></div>
      <Field label={provider === 'cos' ? 'SecretId' : 'AccessKey ID'} value={form.accessKeyId} onChange={(value) => set('accessKeyId', value)} />
      <Field label={provider === 'cos' ? 'SecretKey' : 'AccessKey Secret'} type="password" value={form.secretAccessKey} onChange={(value) => set('secretAccessKey', value)} />
      <Field label="资源目录（可选）" value={form.root || ''} onChange={(value) => set('root', value)} placeholder="assets" />
      <div className="sm:col-span-2">
        <Field label="公开访问域名（发布到该云端时必填）" value={form.publicBaseUrl || ''} onChange={(value) => set('publicBaseUrl', value)} placeholder="https://img.example.com" />
        <p className="mt-1.5 text-[11px] leading-5 text-slate-400">建议使用已绑定的 CDN / 自定义域名；不要填写控制台地址。</p>
      </div>
    </div>
  )
}

/** WebDAV 面板（provider-opendal-extra 插件贡献）。 */
export function WebDavSetupPanel({ restoreProfile, submit, reportMissing, registerSubmit }: SetupPanelProps) {
  const [form, setForm] = useState<CreateWebDavStorageInput>({
    name: restoreProfile?.name ?? 'WebDAV',
    endpoint: '',
    root: restoreProfile?.root ?? '',
    publicBaseUrl: '',
    username: '',
    password: '',
  })
  const set = (key: keyof CreateWebDavStorageInput, value: string) =>
    setForm((current) => ({ ...current, [key]: value }))

  const missing: string[] = []
  if (blank(form.name)) missing.push('显示名称')
  if (notHttp(form.endpoint) || insecureHttp(form.endpoint)) missing.push('WebDAV Endpoint（需 https，或本机 http://127.0.0.1）')
  if (restoreProfile && blank(form.username)) missing.push('重新填写 WebDAV 用户名')
  if (restoreProfile && blank(form.password)) missing.push('重新填写 WebDAV 密码')
  if (blank(form.publicBaseUrl)) missing.push('公开访问域名')
  else if (invalidPublicBaseUrl(form.publicBaseUrl)) missing.push('公开访问域名必须是 http/https URL，不能包含查询参数或片段')

  const run = () => { if (!missing.length) submit({ kind: 'webdav', ...form } satisfies SetupForm) }
  usePanelBridge({ missing, run, reportMissing, registerSubmit })

  return (
    <div className="mt-6 grid grid-cols-1 gap-4 sm:grid-cols-2">
      <Field label="显示名称" value={form.name} onChange={(value) => set('name', value)} />
      <Field label="资源目录（可选）" value={form.root || ''} onChange={(value) => set('root', value)} placeholder="assets" />
      <div className="sm:col-span-2"><Field label="WebDAV Endpoint" value={form.endpoint} onChange={(value) => set('endpoint', value)} placeholder="https://dav.example.com/remote.php/dav/files/user" /></div>
      <Field label="用户名" value={form.username} onChange={(value) => set('username', value)} />
      <Field label="密码 / App Password" type="password" value={form.password} onChange={(value) => set('password', value)} />
      <div className="sm:col-span-2">
        <Field label="公开访问域名（发布到该云端时必填）" value={form.publicBaseUrl || ''} onChange={(value) => set('publicBaseUrl', value)} placeholder="https://files.example.com/public" />
        <p className="mt-1.5 text-[11px] leading-5 text-slate-400">WebDAV 本身不等于公网图床；这里必须填写别人能直接访问资源的公开 URL 前缀。</p>
      </div>
    </div>
  )
}
