import { defineGallery } from '../../gallery';
import { Button } from '../Button/Button';
import { Toolbar } from './Toolbar';
import { ToolbarGroup } from './ToolbarGroup';

export default [
  defineGallery({
    name: 'Toolbar',
    options: Toolbar.options,
    onBackdrop: true,
    render: () => (
      <Toolbar>
        <Button variant="primary" size="lg" icon="plus">New</Button>
        <Button variant="glass" size="lg" icon="ellipsis" label="More" />
      </Toolbar>
    ),
    extras: [
      {
        label: 'Two groups',
        render: () => (
          <Toolbar>
            <ToolbarGroup>
              <Button variant="glass" size="lg" icon="sidebar" label="Show sidebar" />
            </ToolbarGroup>
            <ToolbarGroup>
              <Button variant="primary" size="lg" icon="plus">New</Button>
              <Button variant="glass" size="lg" icon="ellipsis" label="More" />
            </ToolbarGroup>
          </Toolbar>
        ),
      },
    ],
  }),
];
