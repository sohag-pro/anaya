// The gallery reads the source stylesheet. `@anaya/ui/styles.css` is the built file, which this build produces.
// oxlint-disable-next-line no-restricted-imports
import '../src/anaya-ui.css';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './App';

const root = document.getElementById('root');
if (!root) throw new Error('The gallery needs a #root element.');
createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
