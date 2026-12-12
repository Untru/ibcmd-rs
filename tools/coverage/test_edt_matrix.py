import unittest
import xml.etree.ElementTree as ET
from edt_matrix import MD, FORM, model, observe, regressions


class Inventory(unittest.TestCase):
    def setUp(self):
        self.rows = [
            dict(record="enum", name="Mode", literals=["Off", "On", "New"],
                 literals_with_since={"New": "8.5.1"}),
            dict(record="property", format="2.20", key="Register.Dimension.mode",
                 owner="Register", element="Dimension", designer="Mode", enum="Mode"),
            dict(record="property", format="2.20", key="Form.Table.visible",
                 owner="Form", element="Table", designer="Visible", values={"true": 1}),
        ]
        self.index, self.inventory = model(self.rows, "8.3.27.2214", "2.20")

    def test_context(self):
        xml = f'<MetaDataObject xmlns="{MD}" version="2.20"><Register><ChildObjects><Dimension><Properties><Mode>On</Mode></Properties></Dimension></ChildObjects></Register></MetaDataObject>'
        seen = lambda text: observe(ET.fromstring(text), self.index, "2.20")
        self.assertEqual(seen(xml), {"Register.Dimension.mode", "Register.Dimension.mode=On"})
        for wrong in (xml.replace("Register", "Catalog"), xml.replace(MD, "other"),
                      xml.replace("Dimension", "Resource"), xml.replace("2.20", "2.21")):
            self.assertFalse(seen(wrong))
        self.assertNotIn("Register.Dimension.mode=New", self.inventory)
        self.assertEqual(seen(f'<Form xmlns="{FORM}" version="2.20"><Table><Visible>false</Visible></Table></Form>'),
                         {"Form.Table.visible", "Form.Table.visible=false"})
        self.assertIn("Form.Table.visible=true", self.inventory)
        self.assertIn("Register.Dimension.mode=New", model(self.rows, "8.5.1.1150", "2.20")[1])

    def test_regressions(self):
        baseline = {"model": "a", "cases": {"extension": ["a", "b"]}}
        newer = {"model": "a", "cases": {"extension": ["a", "b", "c"]}}
        self.assertFalse(regressions(baseline, newer))
        newer["cases"]["extension"].remove("a")
        self.assertTrue(regressions(baseline, newer))
        newer["model"] = "b"
        self.assertTrue(regressions(baseline, newer)[0].startswith("model"))
