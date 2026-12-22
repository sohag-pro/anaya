import { useState } from 'react';
import { defineGallery } from '../../gallery';
import { CheckCircle } from './CheckCircle';

function Demo({ initial }: { initial: boolean }) {
  const [checked, setChecked] = useState(initial);
  return <CheckCircle checked={checked} onChange={setChecked} label="Done" />;
}

export default [
  defineGallery({
    name: 'CheckCircle',
    options: CheckCircle.options,
    render: () => <Demo initial={false} />,
    extras: [{ label: 'Checked', render: () => <Demo initial /> }],
  }),
];
