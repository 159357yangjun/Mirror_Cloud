import { AssetsPage } from '../pages/AssetsPage'
import { PluginsPage } from '../pages/PluginsPage'
import { SettingsPage } from '../pages/SettingsPage'
import { StoragesPage } from '../pages/StoragesPage'
import { R2SetupPanel, S3SetupPanel } from '../components/kernelSetupPanels'
import type { PageEntry, PluginUiModule, SetupPanelEntry, SettingsSectionEntry } from './types'

/** 内核基础页：存活不依赖任何插件，禁用插件不影响它们。 */
const kernelPages: PageEntry[] = [
  { id: 'assets', pluginId: 'kernel', title: '上传记录', component: AssetsPage, builtin: true, order: 20, icon: 'Boxes' },
  { id: 'storages', pluginId: 'kernel', title: '云端配置', component: StoragesPage, builtin: true, order: 30, icon: 'Cloud' },
  { id: 'plugins', pluginId: 'kernel', title: '插件', component: PluginsPage, builtin: true, order: 60, icon: 'Plug' },
  { id: 'settings', pluginId: 'kernel', title: '设置', component: SettingsPage, builtin: true, order: 70, icon: 'Settings' },
]

/** 内置插件承载的页面：统一由构建期插件目录下的 ui.ts 模块贡献，禁用插件后由 PageHost 返回空，导航随贡献点消失。 */

// 构建期静态收集（ADR 0004）：v1 只从内置插件目录取 UI 模块，不做运行时下载。
// 该 glob 在没有任何插件 UI 时返回空对象，Vite 不报错。
const pluginUiModules = import.meta.glob(['../plugins/*/ui.ts', '../plugins/*/ui.tsx'], {
  eager: true,
}) as Record<string, PluginUiModule>

function collectPluginUiPages(): PageEntry[] {
  const pages: PageEntry[] = []
  for (const module of Object.values(pluginUiModules)) {
    if (Array.isArray(module.pages)) pages.push(...module.pages)
  }
  return pages
}

/** 云端配置弹窗的面板贡献：由构建期插件 ui 模块收集，禁用插件即注销。 */
const setupPanels = new Map<string, SetupPanelEntry>()
// 内核兜底面板先注册（r2/s3），插件面板随后注册且不能覆盖同 id。
for (const entry of [
  { id: 'setup.r2', pluginId: 'kernel', title: 'Cloudflare R2', component: R2SetupPanel, builtin: true },
  { id: 'setup.s3', pluginId: 'kernel', title: 'S3 Compatible', component: S3SetupPanel, builtin: true },
] satisfies SetupPanelEntry[]) {
  setupPanels.set(entry.id, entry)
}
for (const module of Object.values(pluginUiModules)) {
  if (!Array.isArray(module.setupPanels)) continue
  for (const entry of module.setupPanels) {
    // 内核面板优先；重复 id 保留先注册者，与页面 registry 同规则。
    if (setupPanels.has(entry.id)) continue
    setupPanels.set(entry.id, entry)
  }
}

/** 按稳定 id 解析配置面板；未知或插件禁用返回 undefined（调用方渲染空）。 */
export function resolveSetupPanel(id: string): SetupPanelEntry | undefined {
  return setupPanels.get(id)
}

/** 设置页分区贡献：由构建期插件 ui 模块收集，禁用插件即注销；内核分区优先。 */
const settingsSections = new Map<string, SettingsSectionEntry>()
for (const module of Object.values(pluginUiModules)) {
  if (!Array.isArray(module.settingsSections)) continue
  for (const entry of module.settingsSections) {
    if (!settingsSections.has(entry.id)) settingsSections.set(entry.id, entry)
  }
}

/** 解析插件提供的设置分区；未贡献返回 undefined（骨架保留原内联分区）。 */
export function resolveSettingsSection(id: string): SettingsSectionEntry | undefined {
  return settingsSections.get(id)
}

const registry = new Map<string, PageEntry>()
for (const entry of [...kernelPages, ...collectPluginUiPages()]) {
  const existing = registry.get(entry.id)
  // 内核页优先：插件不得覆盖基础页；重复 id 只保留先注册者。
  if (existing?.builtin) continue
  registry.set(entry.id, entry)
}

/** 按稳定 id 解析页面；未知或已注销返回 undefined（调用方渲染空）。 */
export function resolvePage(id: string): PageEntry | undefined {
  return registry.get(id)
}

/** 当前可见页面列表（内核页 + 启用插件页，P1 均为构建期内置）。 */
export function allPages(): PageEntry[] {
  return [...registry.values()]
}

/** 导航项：由页面贡献的 order（与 manifest 一致）排序，稳定 id 兜底同序号。 */
export function navItems(): PageEntry[] {
  return allPages().sort((a, b) => (a.order ?? 100) - (b.order ?? 100) || a.id.localeCompare(b.id))
}
