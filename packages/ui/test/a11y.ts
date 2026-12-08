import axe from 'axe-core';

/** Fails with a readable list when axe finds violations. The region rule is off because tests render outside landmarks. */
export async function expectNoAxeViolations(root: Element): Promise<void> {
  const results = await axe.run(root, { rules: { region: { enabled: false } } });
  if (results.violations.length > 0) {
    const lines = results.violations.map(
      (v) => `${v.id}: ${v.help}\n${v.nodes.map((n) => `  ${n.target.join(' ')}`).join('\n')}`,
    );
    throw new Error(`axe found ${results.violations.length} violation(s):\n${lines.join('\n')}`);
  }
}
