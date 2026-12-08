import { Thing } from 'react-aria-components';
import { Deep } from '@anaya/ui/src/components/Button/Button';
import { Index } from '../../packages/ui/src/index';

export function Forbidden() {
  return (
    <>
      <div className="x" />
      <div style={{ color: 'red' }} />
      <Thing className="x" />
      <button />
      <input />
      <select />
      <textarea />
      <dialog />
      <svg />
      <Deep />
      <Index />
    </>
  );
}
