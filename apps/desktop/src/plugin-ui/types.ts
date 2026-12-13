import type { ComponentType } from 'react'
import type { PortableStorageProfile } from '../lib/desktop'
import type { R2SafeDiagnosis } from '../lib/r2Diagnostics'
import type {
  CreateObjectStorageInput,
  CreateRepositoryStorageInput,
  CreateS3StorageInput,
  CreateWebDavStorageInput,
} from '../types'

/** 贡献点白名单，与 `crates/kernel-api` 的 `ContributionPoint` 同值。 */
export const CONTRIBUTION_POINTS = [
  'provider',
  'image_op',
  'workflow_step',
  'hook',
  'settings',
  'page',
  'command',
  'publish_strategy',
  'tray_item',
] as const

export type ContributionPoint = (typeof CONTRIBUTION_POINTS)[number]

/** 页面贡献：v1 由构建期 registry 收集，禁用插件即注销，不做运行时远程加载。 */
export interface PageEntry {
  /** 稳定贡献 id，例如 `page.publish`。 */
  id: string
  /** 归属插件 id；内核提供的基础页用 `kernel`。 */
  pluginId: string
  title: string
  component: ComponentType
  /** true = 内核提供，插件不能覆盖。 */
  builtin: boolean
  /** 导航顺序（小者在前），与 manifest 贡献的 order 对齐；缺省按注册序。 */
  order?: number
  /** 导航图标名（lucide 图标键），与 manifest 贡献的 icon 对齐。 */
  icon?: string
}

/** 插件 UI 模块约定：默认导出 `pages` / `setupPanels` / `settingsSections` 数组（构建期静态收集）。 */
export interface PluginUiModule {
  pages?: PageEntry[]
  setupPanels?: SetupPanelEntry[]
  settingsSections?: SettingsSectionEntry[]
}

/** 设置页分区贡献：插件提供一个自包含分区，骨架按注册表渲染。 */
export interface SettingsSectionEntry {
  /** 与内核 sections.ts 的 id 对齐，例如 `integration`/`security`。 */
  id: string
  /** 归属插件 id。 */
  pluginId: string
  /** 分区组件（自持 query/mutation 状态）。 */
  component: ComponentType
  /** 内核提供的基础分区用 true，插件不能覆盖。 */
  builtin: boolean
}

/** 云端配置弹窗中的面板贡献：每个云端类型一个面板，构建期收集，禁用插件即注销。 */
export interface SetupPanelEntry {
  /** 稳定贡献 id，例如 `setup.r2`。 */
  id: string
  /** 归属插件 id；内核兜底面板（r2/s3）用 `kernel`。 */
  pluginId: string
  /** 面板标题，注入弹窗头部。 */
  title: string
  /** 面板组件，负责表单状态、校验与字段，弹窗外壳提供提交/确认流。 */
  component: ComponentType<SetupPanelProps>
  /** true = 内核提供，插件不能覆盖。 */
  builtin: boolean
}

/** 面板提交给外壳的表单值：按 provider 类别择一填写。 */
export type SetupForm =
  | ({ kind: 's3' } & CreateS3StorageInput)
  | ({ kind: 'object' } & CreateObjectStorageInput)
  | ({ kind: 'repository' } & CreateRepositoryStorageInput)
  | ({ kind: 'webdav' } & CreateWebDavStorageInput)

/** 面板从弹窗外壳收到的上下文。表单状态、校验与字段完全由面板自持。 */
export interface SetupPanelProps {
  /** 打开时恢复的 profile（可移植配置回填）；无则 null。 */
  restoreProfile: PortableStorageProfile | null
  /** 上次提交失败的信息，面板渲染错误条与诊断块用；无则 null。 */
  failure: SetupFailure | null
  /** 把当前表单与校验结果交给外壳；外壳执行确认流与 mutation。 */
  submit: (form: SetupForm) => void
  /** 把「还需填写」列表上报外壳（页脚展示）。 */
  reportMissing: (fields: string[]) => void
  /** 面板把自己的提交函数注册给外壳（外壳的提交按钮触发它）。 */
  registerSubmit: (run: (() => void) | null) => void
  /** 关闭弹窗。 */
  close: () => void
}

/** 上次提交失败的载荷：错误消息 + 可选富诊断（当前仅 r2 提供诊断）。 */
export interface SetupFailure {
  message: string
  diagnosis: R2SafeDiagnosis | null
}
