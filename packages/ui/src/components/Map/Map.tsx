import { useEffect, useRef, useState } from 'react';
import type * as Leaflet from 'leaflet';
import type { Tone } from '../../tones';

/** A state color for a marker, from the package tones (§5.5). */
export type MapTone = Tone;

export interface MapPoint {
  lat: number;
  lng: number;
}

export interface MapMarker extends MapPoint {
  /** Stays the same while the position moves, so the marker updates in place. */
  id: string;
  tone: MapTone;
  /** Degrees clockwise from north. With it the marker is an arrow pointing that way; without it, a dot. */
  heading?: number;
  /** The marker's accessible name and the first line of its tooltip, such as "Blue hatchback". */
  label: string;
  /** A second line, such as "Moving, 32 km/h". It is part of the accessible name too. */
  detail?: string;
  /** A breathing ring for a live position. Reduce motion stops it. */
  pulse?: boolean;
}

export const mapSizes = ['regular', 'tall'] as const;
export type MapSize = (typeof mapSizes)[number];

export interface MapProps {
  /** Names the map region, such as "Car positions". */
  label: string;
  markers: readonly MapMarker[];
  /** A breadcrumb trail, oldest first, drawn as a dashed line. */
  trail?: readonly MapPoint[];
  /** The view while there are no markers yet. */
  center?: readonly [number, number];
  zoom?: number;
  size?: MapSize;
  /** Shown over the map while there are no markers. */
  emptyMessage?: string;
  /** A tile URL template with `{z}`, `{x}`, `{y}` and optionally `{s}`. */
  tileUrl?: string;
  /** The credit the tile server asks for. */
  attribution?: string;
}

type LeafletModule = typeof Leaflet;

const defaultCenter: readonly [number, number] = [23.8, 90.4];
const defaultTiles = 'https://{s}.tile.openstreetmap.org/{z}/{x}/{y}.png';
const defaultAttribution = '© OpenStreetMap contributors';
/** A single position shows this close. Several fit inside this padding and never zoom in further. */
const focusZoom = 15;
const fitPadding = 36;

const svgNs = 'http://www.w3.org/2000/svg';

/** The accessible name: the label, then the detail. */
const nameOf = (m: MapMarker) => (m.detail ? `${m.label}, ${m.detail}` : m.label);

let leafletStyles: Promise<void> | undefined;

/**
 * Adds Leaflet's stylesheet once, the first time a map mounts, so pages without a map never download it. It goes
 * in a sublayer of components, which the map's own rules beat whatever order the two arrive in.
 */
function loadLeafletStyles(): Promise<void> {
  leafletStyles ??= import('leaflet/dist/leaflet.css?inline').then(({ default: css }) => {
    const style = document.createElement('style');
    style.dataset.anayaLeaflet = '';
    style.textContent = `@layer components.leaflet {\n${css}\n}`;
    document.head.append(style);
  });
  return leafletStyles;
}

function reducedMotion(): boolean {
  return document.documentElement.dataset.motion === 'reduced' || matchMedia('(prefers-reduced-motion: reduce)').matches;
}

/** Draws a marker's look into Leaflet's icon element. Only the shape change replaces its children. */
function paint(el: HTMLElement, m: MapMarker): void {
  const shape = m.heading === undefined ? 'dot' : 'arrow';
  el.dataset.tone = m.tone;
  el.toggleAttribute('data-pulse', Boolean(m.pulse));
  el.setAttribute('role', 'img');
  el.setAttribute('aria-label', nameOf(m));
  if (el.dataset.shape !== shape) {
    el.dataset.shape = shape;
    if (shape === 'dot') {
      const dot = document.createElement('span');
      dot.className = 'a-map-dot';
      el.replaceChildren(dot);
    } else {
      const svg = document.createElementNS(svgNs, 'svg');
      svg.setAttribute('class', 'a-map-arrow');
      svg.setAttribute('viewBox', '0 0 24 24');
      const path = document.createElementNS(svgNs, 'path');
      path.setAttribute('d', 'M12 2.5 19.5 20.5 12 16.5 4.5 20.5Z');
      svg.append(path);
      el.replaceChildren(svg);
    }
  }
  if (m.heading === undefined) el.style.removeProperty('--_heading');
  else el.style.setProperty('--_heading', `${m.heading}deg`);
}

function tooltipOf(m: MapMarker): HTMLElement {
  const box = document.createElement('span');
  const label = document.createElement('span');
  label.className = 'a-map-tooltip-label';
  label.textContent = m.label;
  box.append(label);
  if (m.detail) {
    const detail = document.createElement('span');
    detail.className = 'a-map-tooltip-detail';
    detail.textContent = m.detail;
    box.append(detail);
  }
  return box;
}

interface Live {
  L: LeafletModule;
  map: Leaflet.Map;
  markers: Record<string, { marker: Leaflet.Marker; data: MapMarker }>;
  trail: Leaflet.Polyline | null;
  fitted: boolean;
}

/**
 * A map of positions on raster tiles, drawn by Leaflet. Markers are dots, or arrows when they have a heading,
 * in a state tone. The view fits the first markers once and never moves again on its own, so polling for new
 * positions never pulls the view away from where the reader panned. Leaflet loads in an effect, so importing
 * the package outside a browser is safe.
 */
export function Map({
  label,
  markers,
  trail,
  center = defaultCenter,
  zoom = 6,
  size = 'regular',
  emptyMessage,
  tileUrl = defaultTiles,
  attribution = defaultAttribution,
}: MapProps) {
  const canvasRef = useRef<HTMLDivElement>(null);
  const liveRef = useRef<Live | null>(null);
  const [ready, setReady] = useState(false);
  const [tilesFailed, setTilesFailed] = useState(false);
  // The first view and the tile server are read once, when the map is made.
  const initial = useRef({ center, zoom, tileUrl });

  useEffect(() => {
    let cancelled = false;
    let observer: ResizeObserver | undefined;
    void Promise.all([import('leaflet'), loadLeafletStyles()]).then(([mod]) => {
      // Leaflet ships a UMD bundle: bundlers expose it as the default export, with or without named ones.
      const L = ((mod as { default?: LeafletModule }).default ?? mod) as LeafletModule;
      const el = canvasRef.current;
      if (cancelled || !el) return;
      const still = reducedMotion();
      const map = L.map(el, {
        attributionControl: false,
        zoomAnimation: !still,
        fadeAnimation: !still,
        markerZoomAnimation: !still,
        inertia: !still,
      }).setView([initial.current.center[0], initial.current.center[1]], initial.current.zoom);
      map.zoomControl.getContainer()?.classList.add('a-map-zoom');

      // A tile server that is down fails every tile: count each batch and say so when none loaded.
      let loaded = 0;
      let failed = 0;
      const tiles = L.tileLayer(initial.current.tileUrl, { className: 'a-map-tiles', maxZoom: 19 })
        .on('loading', () => {
          loaded = 0;
          failed = 0;
        })
        .on('tileload', () => {
          loaded += 1;
          setTilesFailed(false);
        })
        .on('tileerror', () => {
          failed += 1;
        })
        .on('load', () => setTilesFailed(failed > 0 && loaded === 0));
      tiles.addTo(map);

      observer = new ResizeObserver(() => map.invalidateSize());
      observer.observe(el);
      liveRef.current = { L, map, markers: {}, trail: null, fitted: false };
      setReady(true);
    });
    return () => {
      cancelled = true;
      observer?.disconnect();
      liveRef.current?.map.remove();
      liveRef.current = null;
    };
  }, []);

  // Markers and the trail update in place on every change; the view moves only for the first markers.
  useEffect(() => {
    const live = liveRef.current;
    if (!ready || !live) return;
    const { L, map } = live;

    const seen = new Set<string>();
    for (const m of markers) {
      seen.add(m.id);
      const existing = live.markers[m.id];
      if (existing) {
        const at = existing.marker.getLatLng();
        if (at.lat !== m.lat || at.lng !== m.lng) existing.marker.setLatLng([m.lat, m.lng]);
        const el = existing.marker.getElement();
        if (el) paint(el, m);
        existing.marker.setTooltipContent(tooltipOf(m));
        existing.data = m;
        continue;
      }
      const icon = L.divIcon({ className: 'a-map-marker', html: '', iconSize: null as unknown as undefined });
      const marker = L.marker([m.lat, m.lng], { icon, keyboard: true, riseOnHover: true })
        .bindTooltip(tooltipOf(m), { direction: 'top', className: 'a-map-tooltip' })
        .addTo(map);
      const el = marker.getElement();
      if (el) paint(el, m);
      live.markers[m.id] = { marker, data: m };
    }
    for (const id of Object.keys(live.markers)) {
      if (seen.has(id)) continue;
      live.markers[id]!.marker.remove();
      delete live.markers[id];
    }

    const points = (trail ?? []).map((p) => [p.lat, p.lng] as [number, number]);
    if (points.length > 1) {
      if (live.trail) live.trail.setLatLngs(points);
      else live.trail = L.polyline(points, { className: 'a-map-trail', interactive: false }).addTo(map);
    } else if (live.trail) {
      live.trail.remove();
      live.trail = null;
    }

    if (!live.fitted && markers.length > 0) {
      live.fitted = true;
      const [first] = markers;
      if (markers.length === 1) map.setView([first!.lat, first!.lng], focusZoom, { animate: false });
      else
        map.fitBounds(
          L.latLngBounds(markers.map((m) => [m.lat, m.lng] as [number, number])),
          { padding: [fitPadding, fitPadding], maxZoom: focusZoom, animate: false },
        );
    }
  }, [ready, markers, trail]);

  const empty = markers.length === 0 && emptyMessage;

  return (
    <div className="a-map" role="region" aria-label={label} data-size={size}>
      <div ref={canvasRef} className="a-map-canvas" />
      {empty ? <div className="a-map-message">{emptyMessage}</div> : null}
      {tilesFailed && !empty ? (
        <div className="a-map-message" role="status">
          Map tiles could not load.
        </div>
      ) : null}
      <div className="a-map-attribution">{attribution}</div>
    </div>
  );
}

/** `size` lists the two heights. */
Map.options = { size: mapSizes } as const;
