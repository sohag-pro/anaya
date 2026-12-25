import {
  applySettings, AppShell, Badge, Button, Logo, Row, ScrollEdge, SearchField, Sidebar, SidebarGroup, SidebarItem, Tab, TabBar, Text, Toolbar,
  useShell,
} from '@anaya/ui';
import { usePage } from '@inertiajs/react';
import { useEffect, useState, type ReactNode } from 'react';
import type { UiSettings } from '@anaya/ui';
import { useLive } from '../lib/live';
import { AppPalette } from './AppPalette';
import { enabledModules, moduleForPath, tabModuleIds, type Module, type ModuleGroup } from '../domain/modules';

const groups: ModuleGroup[] = ['Engineering', 'Life', 'Home'];

type Badges = Partial<Record<string, number>>;

function badgeFor(module: Module, badges: Badges) {
  const count = badges[module.id] ?? 0;
  if (!module.badge || count <= 0) return undefined;
  return <Badge label={module.badge}>{count > 99 ? '99+' : count}</Badge>;
}

function sidebarGroup(key: string, members: Module[], badges: Badges, label?: string) {
  if (members.length === 0) return null;
  return (
    <SidebarGroup key={key} label={label}>
      {members.map((module) => (
        <SidebarItem
          key={module.id}
          id={module.id}
          icon={module.icon}
          label={module.label}
          href={module.route}
          badge={badgeFor(module, badges)}
        />
      ))}
    </SidebarGroup>
  );
}

function AppToolbar({ onToggleSidebar, onSearch }: { onToggleSidebar: () => void; onSearch: () => void }) {
  const { densityComputed } = useShell();
  return (
    <Toolbar>
      {densityComputed === 'medium' && <Button variant="glass" size="lg" icon="sidebar" label="Show sidebar" onPress={onToggleSidebar} />}
      {/* On regular the capsule already blurs, so the field inside it does not (§5.3). */}
      {/* The field only opens the palette, which holds the real search. */}
      <SearchField
        variant={densityComputed === 'regular' ? 'inline' : 'glass'}
        aria-label="Search"
        placeholder="Search"
        value=""
        onFocus={(event) => {
          (event.target as HTMLElement).blur();
          onSearch();
        }}
      />
    </Toolbar>
  );
}

export function AppLayout({ children }: { children: ReactNode }) {
  const { url, props } = usePage<{ appearance?: UiSettings; badges?: Badges }>();
  const appearance = props.appearance;
  const badges = props.badges ?? {};
  // Any write can move a count, so the sidebar listens for them on every page.
  useLive(['badges'], ['badges']);
  // The server renders the saved appearance on first paint; this keeps it in step after each visit.
  useEffect(() => {
    if (appearance) applySettings(appearance);
  }, [appearance]);
  const path = url.split('?')[0] ?? '/';
  const current = path === '/more' ? 'more' : (moduleForPath(path)?.id ?? 'overview');
  // At medium the sidebar floats over the page and stays open only on the page it was opened from.
  const [sidebarOpenOn, setSidebarOpenOn] = useState<string | null>(null);
  const sidebarOpen = sidebarOpenOn === path;
  const [paletteOpen, setPaletteOpen] = useState(false);

  const ungrouped = enabledModules.filter((module) => !module.group);
  const sidebar = (
    <Sidebar
      brand={
        <Row gap="xs" align="center">
          <Logo size="small" />
          <Text variant="headline">Anaya</Text>
        </Row>
      }
      currentItemId={current}
      isOpen={sidebarOpen}
      items={
        <>
          {sidebarGroup('top', ungrouped.filter((module) => module.id !== 'settings'), badges)}
          {groups.map((group) => sidebarGroup(group, enabledModules.filter((module) => module.group === group), badges, group))}
          {sidebarGroup('bottom', ungrouped.filter((module) => module.id === 'settings'), badges)}
        </>
      }
    />
  );
  const tabs = tabModuleIds.map((id) => enabledModules.find((module) => module.id === id)).filter((module) => module !== undefined);
  const tabBar = (
    <TabBar
      currentItemId={tabs.some((module) => module.id === current) ? current : 'more'}
      items={
        <>
          {tabs.map((module) => (
            <Tab key={module.id} id={module.id} icon={module.icon} label={module.label} href={module.route} />
          ))}
          <Tab id="more" icon="ellipsis" label="More" href="/more" />
        </>
      }
    />
  );

  return (
    <AppShell sidebar={sidebar} toolbar={
        <AppToolbar onToggleSidebar={() => setSidebarOpenOn(sidebarOpen ? null : path)} onSearch={() => setPaletteOpen(true)} />
      } tabBar={tabBar}>
      <ScrollEdge />
      {children}
      <AppPalette isOpen={paletteOpen} onOpenChange={setPaletteOpen} />
    </AppShell>
  );
}
