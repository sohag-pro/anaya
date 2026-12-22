import { defineGallery } from '../../gallery';
import { Text } from '../Text/Text';
import { Section } from './Section';

export default [
  defineGallery({
    name: 'Section',
    options: Section.options,
    onBackdrop: true,
    render: () => (
      <Section title="Needs you" count={3} link={{ href: '/inbox', label: 'Show all' }}>
        <Text>Three items are waiting.</Text>
      </Section>
    ),
  }),
];
