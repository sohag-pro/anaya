import type { Material } from './Surface';

export function surfaceRoot(material: Material, ownClass: string): { className: string; 'data-material': Material } {
  return { className: `a-surface ${ownClass}`, 'data-material': material };
}
