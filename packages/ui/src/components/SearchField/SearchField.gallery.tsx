import { defineGallery } from '../../gallery';
import { Toolbar } from '../Toolbar/Toolbar';
import { SearchField } from './SearchField';

export default [
  defineGallery({
    name: 'SearchField',
    options: SearchField.options,
    onBackdrop: true,
    render: ({ variant }) => <SearchField variant={variant} aria-label="Search" placeholder="Search" />,
    extras: [
      {
        label: 'In a toolbar',
        render: () => (
          <Toolbar>
            <SearchField aria-label="Search" placeholder="Search" />
          </Toolbar>
        ),
      },
    ],
  }),
];
