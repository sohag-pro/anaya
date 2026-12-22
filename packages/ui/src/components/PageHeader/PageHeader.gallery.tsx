import { defineGallery } from '../../gallery';
import { Button } from '../Button/Button';
import { Row } from '../../layout/Row';
import { SearchField } from '../SearchField/SearchField';
import { PageHeader } from './PageHeader';

export default [
  defineGallery({
    name: 'PageHeader',
    options: PageHeader.options,
    onBackdrop: true,
    render: () => (
      <PageHeader
        title="Good evening"
        subtitle="Monday, 8 December"
        actions={
          <Row controls>
            <SearchField aria-label="Search" placeholder="Search" />
            <Button variant="primary" icon="plus">New</Button>
            <Button variant="glass" icon="ellipsis" label="More" />
          </Row>
        }
      />
    ),
  }),
];
